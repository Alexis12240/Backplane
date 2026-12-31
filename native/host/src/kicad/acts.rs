//! The parts a hand works (docs/kicad-sim.md, "Parts that are worked"): what each kind of them is to a person (it is pressed, thrown, turned or
//! plugged in) and to the circuit (which pins its contact joins, and when). One table says it, `of`; everything after it goes by `Does` and the
//! contacts, so another kind of part is another row there. What the pins of a part do is known from its KiCad symbol or footprint, or it is not
//! worked at all: a guess here would close a circuit that is open. Pure, tested; livesim.rs runs it.
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// A closed contact, ohms, and an open one: Omron B3F, Cat. No. A070, "Contact resistance 100 mΩ max. (initial value)", "Insulation resistance
/// 100 MΩ min." (at 250 VDC). Taken for every switch whose own nobody gave.
pub const CLOSED: f64 = 0.1;
pub const OPEN: f64 = 1e8;
/// A plug pulled out joins nothing: a number for SPICE, which takes no infinity.
const OUT: f64 = 1e12;
/// What a voltmeter loads a net with, ohms: 10 MΩ, as handheld meters commonly have. An assumption: no maker's sheet was read for it. One is on each side of every contact and on what a supply feeds, or a
/// net that is let go of would show the volts that leak through 100 MΩ, which nobody reads at a bench.
const METER: f64 = 1e7;
/// How far a button's cap goes in before its contact closes, mm: Omron B3F (the same sheet), "Pretravel (PT) 0.25 +0.2/-0.1 mm". And how far round a
/// potentiometer goes, degrees: Alps RK09K, "Total rotational angle 280°±5°". Assumptions for the parts of other makers.
const DOWN_MM: f64 = 0.25;
const TURN_DEG: f64 = 280.0;
/// What stays between a potentiometer's wiper and its end, of its whole. An assumption, for a turned-down one not to be a perfect short.
const END: f64 = 0.001;

/// What a hand does to it. `Press` springs back; `Throw` stays; `Turn` goes from 0 to 1, clockwise; `Plug` is what feeds the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does { Press, Throw, Turn, Plug }
impl Does { pub fn name(self) -> &'static str { match self { Does::Press => "press", Does::Throw => "throw", Does::Turn => "turn", Does::Plug => "plug" } } }

/// Two pins that are joined while the part stands on one side of its middle.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact { /** a pin; `1|2`: either, being one inside the part */ pub a: String, pub b: String,
    /** joined while it is worked (pressed, thrown over), else while it is not; of what turns, the half that grows with it */ pub worked: bool }
#[derive(Clone, Debug, PartialEq)]
pub struct Act { pub part: String, pub does: Does, pub contacts: Vec<Contact>, /** a potentiometer's whole, ohms: its pins are the end, the wiper and the other end */ pub ohms: f64, /** where it stands to begin with */ pub rest: f64,
    /** what feeds the board through it, by the name of its device in the directives */ pub device: String }

/// `4k7`, `10k`, `2.2M`, `100R`, `100`: ohms.
pub fn ohms(text: &str) -> Option<f64> {
    let t: String = text.trim().split([' ', '/', ',']).next()?.trim_end_matches(['Ω', 'Ω']).to_string();
    let at = t.find(|c: char| c.is_ascii_alphabetic());
    let (num, by) = match at {
        None => (t, 1.0),
        Some(i) => { let by = match t.as_bytes()[i] { b'k' | b'K' => 1e3, b'M' => 1e6, b'R' | b'r' => 1.0, _ => return None }; let rest = &t[i + 1..];
            if !rest.chars().all(|c| c.is_ascii_digit()) || (t[..i].contains('.') && !rest.is_empty()) { return None }
            (if rest.is_empty() { t[..i].to_string() } else { format!("{}.{rest}", &t[..i]) }, by) }
    };
    num.parse::<f64>().ok().map(|n| n * by).filter(|n| *n > 0.0 && n.is_finite())
}

/// What a hand does to a part and what that joins: by its symbol, else by its footprint where that names the kind and it has the kind's pins. None: not
/// a part that is worked. Err: it is one, and what its pins do is not known.
pub fn of(part: &str, symbol: &str, print: &str, value: &str, pins: &[String]) -> Option<Result<Act, String>> {
    let entry = symbol.rsplit(':').next().unwrap_or("");
    let foot = print.rsplit(':').next().unwrap_or("").to_ascii_uppercase();
    let make = |does, contacts: &[(&str, &str, bool)], ohms| Ok(Act { part: part.into(), does, contacts: contacts.iter().map(|c| Contact { a: c.0.into(), b: c.1.into(), worked: c.2 }).collect(), ohms, rest: if does == Does::Turn { 0.5 } else { 0.0 }, device: String::new() });
    let letters: String = part.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let is = |n: usize| pins.len() == n;
    // the symbols of KiCad's Switch and Device libraries, by what their drawing joins
    let known = match entry {
        "SW_Push" | "SW_Push_45deg" | "SW_MEC_5E" | "SW_Push_LED" | "SW_Omron_B3FS" => Some(make(Does::Press, &[("1", "2", true)], 0.0)),
        // the two pins of each side are one: 1 and 2, 3 and 4
        "SW_MEC_5G" => Some(make(Does::Press, &[("1|2", "3|4", true)], 0.0)),
        "SW_Push_Dual" => Some(make(Does::Press, &[("1", "2", true), ("3", "4", true)], 0.0)),
        "SW_Push_Open" => Some(make(Does::Press, &[("1", "2", false)], 0.0)),
        "SW_Push_SPDT" => Some(make(Does::Press, &[("2", "1", false), ("2", "3", true)], 0.0)),
        "SW_SPST" | "SW_DIP_x01" => Some(make(Does::Throw, &[("1", "2", true)], 0.0)),
        "SW_SPDT" => Some(make(Does::Throw, &[("2", "1", false), ("2", "3", true)], 0.0)),
        "SW_DPDT_x2" => Some(make(Does::Throw, &[("2", "1", false), ("2", "3", true), ("5", "4", false), ("5", "6", true)], 0.0)),
        _ => None,
    };
    if let Some(k) = known { return Some(k) }
    let turns = entry.starts_with("R_Potentiometer") || letters == "RV" || foot.starts_with("POTENTIOMETER_");
    if turns {
        if entry.contains("Dual") || !is(3) { return Some(Err(format!("{part} has {} pins: which are its ends and its wiper is not known", pins.len()))) }
        return Some(ohms(value).ok_or(format!("{part}'s value ({value}) is not its resistance")).and_then(|o| make(Does::Turn, &[("1", "2", true), ("2", "3", false)], o)));
    }
    let button = foot.starts_with("SW_PUSH") || foot.starts_with("PUSH_") || foot.starts_with("SW_TACTILE");
    let throws = foot.starts_with("SW_SPST") || foot.starts_with("SW_DIP_SPSTX01") || (foot.starts_with("SW_") && foot.contains("SPDT"));
    if button && is(2) { return Some(make(Does::Press, &[("1", "2", true)], 0.0)) }
    if throws && foot.contains("SPDT") && is(3) { return Some(make(Does::Throw, &[("2", "1", false), ("2", "3", true)], 0.0)) }
    if throws && is(2) { return Some(make(Does::Throw, &[("1", "2", true)], 0.0)) }
    if button || throws || entry.starts_with("SW_") || letters == "SW" { return Some(Err(format!("{part}: which of its {} pins it joins is not known", pins.len()))) }
    None
}
/// The part as it is on its board, where `net` is each connected pad's net: a contact with a pin nobody connected joins nothing. None: it has none left.
pub fn wired(mut a: Act, net: &BTreeMap<String, String>) -> Result<Option<Act>, String> {
    let part = a.part.clone();
    let pick = |pins: &str| -> Result<Option<String>, String> {
        let on: Vec<(&str, &String)> = pins.split('|').filter_map(|p| Some((p, net.get(&format!("{part}.{p}"))?))).collect();
        if on.windows(2).any(|w| w[0].1 != w[1].1) { return Err(format!("{part}: its pins {pins} are one inside it and are on two nets of the board")) }
        Ok(on.first().map(|p| p.0.to_string()))
    };
    let mut out = vec![];
    for c in &a.contacts { if let (Some(x), Some(y)) = (pick(&c.a)?, pick(&c.b)?) { out.push(Contact { a: x, b: y, worked: c.worked }) } }
    a.contacts = out;
    Ok((!a.contacts.is_empty()).then_some(a))
}
/// What feeds the board through a connector: a voltage source of the directives that touches it, plugged in to begin with.
pub fn plug(part: &str, device: &str) -> Act { Act { part: part.into(), does: Does::Plug, contacts: vec![], ohms: 0.0, rest: 1.0, device: device.into() } }

/// Each contact of the parts: the pad a current goes in at, the one it leaves by, and the ammeter it goes through.
pub fn meters(acts: &[Act]) -> Vec<(String, String, String)> {
    acts.iter().enumerate().flat_map(|(n, a)| a.contacts.iter().enumerate().map(move |(m, c)| (format!("{}.{}", a.part, c.a), format!("{}.{}", a.part, c.b), format!("Vact{n}_{m}")))).collect()
}
/// The parts as they stand to begin with, in SPICE's words. `node`: the node a pad is on.
pub fn still(acts: &[Act], node: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = joined(acts, node, |n, a, m| {
        let ohms = if a.does == Does::Turn { share(a.rest, a.contacts[m].worked) * a.ohms } else if (a.rest > 0.5) == a.contacts[m].worked { CLOSED } else { OPEN };
        (format!("Ract{n}_{m}"), format!("{ohms:e}"))
    });
    out.extend(volted(acts, node, &[]));
    out
}
/// How much of a potentiometer turned to `to` lies between its first end and its wiper (`first`), or its wiper and the other end.
fn share(to: f64, first: bool) -> f64 { END + (1.0 - 2.0 * END) * if first { to } else { 1.0 - to } }
/// A voltmeter on each net of a contact, and on those in `more`.
fn volted(acts: &[Act], node: &BTreeMap<String, String>, more: &[String]) -> Vec<String> {
    let of = acts.iter().filter(|a| a.does != Does::Turn).flat_map(|a| a.contacts.iter().flat_map(move |c| [&c.a, &c.b]).filter_map(move |p| node.get(&format!("{}.{p}", a.part))));
    let on: std::collections::BTreeSet<&String> = of.chain(more).filter(|n| *n != "0" && !n.eq_ignore_ascii_case("gnd")).collect();
    on.into_iter().enumerate().map(|(i, n)| format!("Ractv{i} {n} 0 {METER:e}")).collect()
}
/// Each contact: an ammeter from its first pin, and behind it to its second what `what` says (a device's name, and what follows its nodes).
fn joined(acts: &[Act], node: &BTreeMap<String, String>, what: impl Fn(usize, &Act, usize) -> (String, String)) -> Vec<String> {
    let mut out = vec![];
    for (n, a) in acts.iter().enumerate() { for (m, c) in a.contacts.iter().enumerate() {
        let at = |pin: &str| node.get(&format!("{}.{pin}", a.part)).map_or("0", String::as_str);
        let (name, rest) = what(n, a, m);
        out.push(format!("Vact{n}_{m} {} act{n}_{m} dc 0", at(&c.a)));
        out.push(format!("{name} act{n}_{m} {} {rest}", at(&c.b)));
    } }
    out
}
/// A netlist with the model files it names written into it: a case is kept after its project has moved, and is read for what its parts answer. A file
/// `read` does not have stays named.
pub fn whole(netlist: &str, read: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    for l in netlist.lines() {
        let named = l.trim().get(..9).filter(|w| w.eq_ignore_ascii_case(".include ")).map(|_| l.trim()[9..].trim().trim_matches('"'));
        match named.and_then(&read) {
            // (the file's own remarks and its end are not the circuit's)
            Some(t) => for l in t.lines().filter(|l| { let l = l.trim(); !l.is_empty() && !l.starts_with('*') && !l.eq_ignore_ascii_case(".end") }) { out.push_str(l.trim_end()); out.push('\n') },
            None => { out.push_str(l); out.push('\n') }
        }
    }
    out
}
/// What a model can say by a node of its .subckt, `bp_` and one of these; `bp_rail_a` is the half A of a part with two.
const ANSWERS: [&str; 8] = ["arm", "tone", "rpm", "open", "reg", "degc", "rail", "out"];
/// What the parts whose model says so answer with: the part, what of it is told (`ANSWERS`), and the node it is read at. A model says
/// it by a node of that name after `bp_` inside its .subckt (references/answering.lib).
pub fn answers(lines: &[String]) -> Vec<(String, &'static str, String)> {
    let (mut models, mut at, mut parts) = (BTreeMap::<String, Vec<(&'static str, String)>>::new(), vec![], vec![]);
    for l in lines {
        let low = l.trim().to_ascii_lowercase();
        let w: Vec<&str> = low.split_whitespace().collect();
        match w.first() {
            Some(&".subckt") => at.push(w.get(1).unwrap_or(&"").to_string()),
            Some(&".ends") => { at.pop(); }
            Some(f) if at.is_empty() && f.starts_with('x') => {
                let of = w[1..].iter().take_while(|t| !t.contains('=') && **t != "params:").last().unwrap_or(&"").to_string();
                parts.push((l.split_whitespace().next().unwrap_or("").to_string(), of));
            }
            Some(_) if at.len() == 1 => for (k, half) in w[1..].iter().filter_map(|t| t.strip_prefix("bp_")).map(|t| t.split_once('_').unwrap_or((t, ""))) {
                let Some(k) = ANSWERS.iter().find(|a| **a == k) else { continue };
                let m = models.entry(at[0].clone()).or_default();
                if !m.contains(&(*k, half.to_string())) { m.push((*k, half.to_string())) }
            },
            _ => {}
        }
    }
    // (KiCad puts an X before the reference of a part that has none)
    parts.into_iter().flat_map(|(x, of)| models.get(&of).cloned().unwrap_or_default().into_iter().map(move |(k, half)| {
        let part = if x[1..].starts_with(|c: char| c.is_ascii_alphabetic()) { x[1..].to_string() } else { x.clone() };
        (part + &half.to_ascii_uppercase(), k, format!("{}.bp_{k}{}{half}", x.to_ascii_lowercase(), if half.is_empty() { "" } else { "_" }))
    })).collect()
}
/// A number as SPICE writes it: `4.7k`, `1meg`, `5mA`.
fn number(text: &str) -> Option<f64> {
    let t = text.trim().to_ascii_lowercase();
    let end = t.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || "+-".contains(*c) && (*i == 0 || t[..*i].ends_with('e')) || *c == 'e' && t[i + 1..].starts_with(|n: char| n.is_ascii_digit() || n == '-' || n == '+'))).map_or(t.len(), |(i, _)| i);
    let of = match &t[end..] { r if r.starts_with("meg") => 1e6, r => match r.chars().next() { Some('t') => 1e12, Some('g') => 1e9, Some('k') => 1e3, Some('m') => 1e-3, Some('u') => 1e-6, Some('n') => 1e-9, Some('p') => 1e-12, Some('f') => 1e-15, _ => 1.0 } };
    t[..end].parse::<f64>().ok().map(|n| n * of)
}
/// A diode or a transistor whose model is a plain `.model`: what it does is told from the volts of its nodes (`does`).
#[derive(Debug, PartialEq)]
pub struct Device { pub part: String, pub is: &'static str, /** anode, cathode; collector, base, emitter; drain, gate, source */ pub nodes: Vec<String>, /** the breakdown volts of a diode (0: its model has none); -1 for a PNP, 1 for an NPN; the threshold of a MOSFET, and its sign the same */ pub k: f64, pub sign: f64 }
pub fn devices(lines: &[String]) -> Vec<Device> {
    let (mut models, mut parts, mut deep) = (BTreeMap::<String, String>::new(), vec![], 0);
    let mut whole: Vec<String> = vec![];
    for l in lines { match (l.trim_start().strip_prefix('+'), whole.last_mut()) { (Some(more), Some(w)) => { w.push(' '); w.push_str(more) } _ => whole.push(l.trim().to_string()) } }
    for l in &whole {
        let low = l.to_ascii_lowercase().replace(['(', ')', ','], " ").replace(" =", "=").replace("= ", "=");
        let w: Vec<&str> = low.split_whitespace().collect();
        match w.first() {
            Some(&".subckt") => deep += 1,
            Some(&".ends") => deep -= 1,
            _ if deep > 0 => {}
            Some(&".model") if w.len() > 2 => { models.insert(w[1].into(), w[2..].join(" ")); }
            Some(f) if f.starts_with(['d', 'q', 'm']) => parts.push((l.split_whitespace().next().unwrap_or("").to_string(), w[1..].iter().map(|s| s.to_string()).collect::<Vec<_>>())),
            _ => {}
        }
    }
    parts.into_iter().filter_map(|(name, w)| {
        let (is, pins) = match name.as_bytes()[0].to_ascii_lowercase() { b'd' => ("diode", 2), b'q' => ("bjt", 3), _ => ("fet", 3) };
        // (a transistor may have one more node, its substrate or its body, before the name of its model)
        let model = w.iter().skip(pins).take(2).find_map(|m| models.get(m))?;
        let of = |k: &str| model.split_whitespace().find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).and_then(number);
        let kind = model.split_whitespace().next().unwrap_or("");
        let down = ["pnp", "pmos"].contains(&kind) || model.split_whitespace().any(|p| p == "pchan");
        let known = match is { "diode" => kind == "d", "bjt" => ["npn", "pnp"].contains(&kind), _ => ["nmos", "pmos", "vdmos"].contains(&kind) };
        let sign = if down { -1.0 } else { 1.0 };
        let k = match is { "diode" => of("bv").unwrap_or(0.0).abs(), "bjt" => 0.0, _ => of("vto").or_else(|| of("vth0")).unwrap_or(0.0) * sign };
        // (KiCad puts the letter of SPICE before a reference that does not begin with it: it is the part's name without it)
        let part = if name[1..].starts_with(|c: char| c.is_ascii_alphabetic()) { name[1..].to_string() } else { name };
        (known && w.len() > pins).then(|| Device { part, is, nodes: w[..pins].to_vec(), k, sign })
    }).collect()
}
/// The current a diode or a transistor is said to conduct from, amps: under it is what leaks. An assumption: a small-signal part leaks nanoamps, a
/// Schottky up to a milliamp in reverse, which is told by its breakdown volts and not by this.
pub const FLOWS: f64 = 1e-4;
/// What a diode does, by the volts from its anode to its cathode: 1 it conducts, 0 it blocks, -1 it holds a voltage in reverse (a zener).
pub fn diode(v: f64, amps: f64, breaks: f64) -> f64 { if amps < FLOWS { 0.0 } else if v > 0.0 { 1.0 } else if breaks > 0.0 && -v > 0.8 * breaks { -1.0 } else { 0.0 } }
/// What a transistor does: 0 off, 1 fully on, 0.5 in between, where it amplifies and warms. A bipolar one is saturated with both its junctions forward
/// biased; a MOSFET is in its ohmic region with VDS under VGS - VT (Sedra and Smith, Microelectronic Circuits, chapters 5 and 6).
/// `out`: collector or drain to emitter or source; `on`: base or gate to it; both turned over for a PNP or a P channel.
pub fn transistor(bipolar: bool, out: f64, on: f64, amps: f64, threshold: f64) -> f64 {
    if amps < FLOWS { 0.0 } else if if bipolar { out < on } else { out < on - threshold } { 1.0 } else { 0.5 }
}
/// The part whose half is told: U3 for U3A, where a half is what a model says of it.
pub fn body<'a>(what: &str, part: &'a str) -> &'a str { if ["rail", "out"].contains(&what) { part.trim_end_matches(|c: char| c.is_ascii_uppercase()) } else { part } }
/// What a resistor or a capacitor bears, by its footprint and its value: watts for a resistor, volts for a capacitor (0: not known), and if it has a
/// plus side. The watts are what the makers of that size give at 70 C: Vishay D/CRCW e3 (20035, 2025) for chips, Yageo CFR (2023) for a body with leads.
/// A value that says its own (`10uF/16V`, `1R 2W`) goes first.
pub fn bears(print: &str, value: &str) -> (f64, bool) {
    let name = print.rsplit(':').next().unwrap_or("");
    let said = |u: char| value.split(|c: char| c.is_whitespace() || "/,;_".contains(c)).skip(1).filter_map(|w| w.trim().strip_suffix([u, u.to_ascii_lowercase()])).find_map(number);
    if name.starts_with("R_") {
        const SIZES: [(&str, f64); 13] = [("_0402_", 0.1), ("_0603_", 0.125), ("_0805_", 0.125), ("_1206_", 0.25), ("_1210_", 0.5), ("_1218_", 1.0), ("_2010_", 0.75), ("_2512_", 1.0), ("DIN0204_", 1.0 / 6.0), ("DIN0207_", 0.25), ("DIN0309_", 0.5), ("DIN0414_", 1.0), ("DIN0516_", 2.0)];
        return (said('W').or_else(|| SIZES.iter().find(|s| name.contains(s.0)).map(|s| s.1)).unwrap_or(0.0), false)
    }
    (said('V').unwrap_or(0.0), name.starts_with("CP_"))
}
/// From how many farads a capacitor is looked at, and its charge always told: under the second it is over before it can be followed, and it is told only
/// with volts it does not bear. Both are assumptions.
const SEEN: [f64; 2] = [1e-6, 1e-4];
/// The capacitors of a netlist that are told: the part, its two nodes, and if its charge always is.
pub fn capacitors(lines: &[String]) -> Vec<(String, [String; 2], bool)> {
    let mut deep = 0;
    lines.iter().filter_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        let low = w.first()?.to_ascii_lowercase();
        if low == ".subckt" { deep += 1 } else if low == ".ends" { deep -= 1 }
        if deep > 0 || !low.starts_with('c') || w.len() < 4 { return None }
        let of = w[3..].iter().find_map(|v| number(v.trim_start_matches("C=").trim_start_matches("c=").trim_matches(['{', '}', '\''])))?;
        (of >= SEEN[0]).then(|| (w[0].to_string(), [w[1].to_ascii_lowercase(), w[2].to_ascii_lowercase()], of >= SEEN[1]))
    }).collect()
}
/// What a capacitor does with its volts: 0 it holds them, 1 they are more than it is made for, -1 they are the wrong way round, by more than the
/// volt an electrolytic bears for a moment.
pub fn charge(volts: f64, most: f64, plus: bool) -> f64 { if plus && volts < -1.0 { -1.0 } else if most > 0.0 && volts.abs() > most { 1.0 } else { 0.0 } }
/// The netlist of a case with its parts worked by hand while it runs. `metered`: the devices of the directives whose current is read and that are no
/// source, each behind an ammeter (`Vactd_NAME`). `netlist` is KiCad's, whose analysis and whose own lines for the parts (`still`
/// is not in it) are left out. Each part has a node of its own, `actlN`, that livesim.rs drives with where the part stands.
pub fn live(netlist: &str, acts: &[Act], node: &BTreeMap<String, String>, metered: &[String], step: f64, long: f64) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let (mut control, mut fed, mut left, mut deep) = (false, vec![], false, 0);
    let mut supplied: Vec<String> = vec![];
    for (i, l) in netlist.lines().enumerate() {
        let low = l.trim().to_ascii_lowercase();
        if low.starts_with(".control") { control = true }
        let skip = control || [".op", ".tran", ".ac", ".dc ", ".end", ".probe", ".save", ".meas", ".noise", ".tf", ".sp ", ".four"].iter().any(|w| low.starts_with(w)) && !low.starts_with(".ends") && !low.starts_with(".option");
        if low.starts_with(".endc") { control = false }
        // (a line goes on in the next one that begins with a plus)
        if low.starts_with('+') { if !left { out.push(l.trim_end().to_string()) } continue }
        left = i > 0 && (skip || low.is_empty() || low.starts_with('*'));
        if left { continue }
        if low.starts_with(".subckt") { deep += 1 } else if low.starts_with(".ends") { deep -= 1 }
        if deep > 0 { out.push(l.trim_end().to_string()); continue }
        // what feeds the board goes through a contact of its own
        let first = low.split_whitespace().next().unwrap_or("").to_string();
        if let Some(n) = acts.iter().position(|a| a.does == Does::Plug && a.device.eq_ignore_ascii_case(&first)).filter(|_| i > 0) {
            let w: Vec<&str> = l.split_whitespace().collect();
            if w.len() > 3 { out.push(format!("{} actp{n} {}", w[0], w[2..].join(" "))); supplied.push(w[1].to_string()); fed.push(format!("Sact{n}_p actp{n} {} actl{n} 0 ACTPLUG", w[1])); continue }
        }
        if let Some(d) = metered.iter().find(|d| d.eq_ignore_ascii_case(&first)).filter(|_| i > 0) {
            let w: Vec<&str> = l.split_whitespace().collect();
            if w.len() > 3 { out.push(format!("{} actd_{d} {}", w[0], w[2..].join(" "))); fed.push(format!("Vactd_{d} {} actd_{d} dc 0", w[1])); continue }
        }
        out.push(l.trim_end().to_string());
    }
    if out.is_empty() { out.push("live".into()) }
    out.extend(fed);
    for (n, _) in acts.iter().enumerate() { out.push(format!("Vactl{n} actl{n} 0 dc 0 external")); out.push(format!("Ractl{n} actl{n} 0 1meg")) }
    out.extend(joined(acts, node, |n, a, m| match (a.does, a.contacts[m].worked) {
        (Does::Turn, _) => { let way = if a.contacts[m].worked { format!("V(actl{n})") } else { format!("(1-V(actl{n}))") }; (format!("Ract{n}_{m}"), format!("r='{:e}*({END}+{}*{way})'", a.ohms, 1.0 - 2.0 * END)) }
        (_, true) => (format!("Sact{n}_{m}"), format!("actl{n} 0 ACTON")),
        (_, false) => (format!("Sact{n}_{m}"), format!("0 actl{n} ACTOFF")),
    }));
    out.extend(volted(acts, node, &supplied));
    out.push(format!(".model ACTON SW(Ron={CLOSED} Roff={OPEN:e} Vt=0.5 Vh=0.05)"));
    out.push(format!(".model ACTPLUG SW(Ron={CLOSED} Roff={OUT:e} Vt=0.5 Vh=0.05)"));
    out.push(format!(".model ACTOFF SW(Ron={CLOSED} Roff={OPEN:e} Vt=-0.5 Vh=0.05)"));
    // (the charge SPICE minds by default, 1e-14 C, has it crawl over picofarads nobody can see: this is ten of them by a volt)
    if !out.iter().any(|l| l.to_ascii_lowercase().contains("chgtol")) { out.push(".options chgtol=1e-11".into()) }
    out.push(format!(".tran {step} {long} 0 {step}"));
    out.push(".end".into());
    out
}
/// A device whose own current ngspice keeps.
pub fn sourced(device: &str) -> bool { device.starts_with(['V', 'v']) }
/// The ammeter `live` puts before a device that is no source.
pub fn meter_of(device: &str) -> String { format!("Vactd_{device}") }
/// The node of a net nothing simulated is on, by the name KiCad's netlist would give it: SPICE takes no space, bracket, comma or equals sign.
pub fn node(net: &str) -> String {
    let n: String = net.replace("{slash}", "/").chars().map(|c| if c.is_whitespace() || "()=,{}".contains(c) { '_' } else { c }).collect();
    if n.eq_ignore_ascii_case("gnd") { "0".into() } else { n }
}
/// The most text a case keeps to be worked, bytes: a vendor's model can be a book.
const TEXT_MAX: usize = 200_000;
/// What a case keeps for its parts to be worked: the netlist, what is read of it, and which of those each net and pad is. `taps`: each pad, its net,
/// the ammeter its current is in and which way it goes.
pub fn kept(netlist: &str, acts: &[Act], pins: &BTreeMap<String, String>, hanging: &[String], metered: &[String], nodes: &BTreeMap<String, String>, taps: &[(String, String, String, f64)], bears: &BTreeMap<String, (f64, bool)>, programs: &BTreeMap<String, (Vec<u8>, f64)>) -> Value {
    if netlist.is_empty() || netlist.len() > TEXT_MAX { return Value::Null }
    let mut lines = live(netlist, acts, pins, metered, super::livesim::STEP, super::livesim::LONG);
    let end = lines.len() - 2;
    lines.splice(end..end, hanging.iter().cloned());
    let mut read: Vec<String> = vec![];
    let mut at = |n: String| match read.iter().position(|r| *r == n) { Some(i) => i, None => { read.push(n); read.len() - 1 } };
    let nets: Vec<Value> = nodes.iter().map(|(net, n)| json!([net, if n == "0" || n.eq_ignore_ascii_case("gnd") { Value::Null } else { json!(at(n.to_ascii_lowercase())) }])).collect();
    let pads: Vec<Value> = taps.iter().map(|(p, n, m, way)| json!([p, n, at(format!("{}#branch", m.to_ascii_lowercase())), way])).collect();
    let mut told: Vec<Value> = answers(&lines).into_iter().map(|(part, what, node)| json!([part, what, at(node)])).collect();
    told.extend(devices(&lines).into_iter().map(|d| {
        let of: Vec<Value> = d.nodes.into_iter().map(|n| if n == "0" || n == "gnd" { Value::Null } else { json!(at(n)) }).collect();
        json!([d.part, d.is, of, d.k, d.sign])
    }));
    told.extend(capacitors(&lines).into_iter().map(|(part, n, always)| {
        let (most, plus) = bears.get(&part).copied().unwrap_or_default();
        let of: Vec<Value> = n.into_iter().map(|n| if n == "0" || n == "gnd" { Value::Null } else { json!(at(n)) }).collect();
        json!([part, "charge", of, most, plus, always])
    }));
    // (a resistor is told once it takes more than it bears)
    told.extend(bears.iter().filter(|(r, b)| r.starts_with('R') && b.0 > 0.0 && taps.iter().any(|t| t.0.rsplit_once('.').is_some_and(|p| p.0 == r.as_str()))).map(|(r, b)| json!([r, "load", null, b.0])));
    let (mut chips, drives) = super::chips::found(&lines, programs, &mut at);
    let end = lines.len() - 2;
    lines.splice(end..end, drives);
    // (its pins, and not what feeds it)
    for c in &mut chips { c["pads"] = taps.iter().filter(|t| t.0.rsplit_once('.').is_some_and(|p| c["ref"] == p.0) && nodes.get(&t.1).is_some_and(|n| { let n = n.to_ascii_lowercase(); n != "0" && c["fed"].as_array().is_some_and(|f| !f.iter().any(|f| *f == n.as_str())) })).map(|t| json!(t.0)).collect() }
    let mut v = json!({"answers": told, "lines": lines, "read": read, "acts": said(acts), "nets": nets, "pads": pads});
    if !chips.is_empty() { v["chips"] = json!(chips) }
    v
}
/// The parts as the window has them: `{ref, does, at}`, in the order livesim.rs knows them by.
pub fn said(acts: &[Act]) -> Value { acts.iter().map(|a| {
    let mut v = json!({"ref": a.part, "does": a.does.name(), "at": a.rest});
    match a.does { Does::Press => v["down_mm"] = json!(DOWN_MM), Does::Turn => { v["turn_deg"] = json!(TURN_DEG); v["ohms"] = json!(a.ohms) } _ => {} }
    v
}).collect() }

#[cfg(test)]
#[path = "acts_tests.rs"]
mod tests;
