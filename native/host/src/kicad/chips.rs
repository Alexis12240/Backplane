//! Chips that run a program inside a circuit that is worked (docs/kicad-sim.md, "A program on a chip"). A case names the compiled program of a part whose
//! model has pins the hub moves (`chip_` nodes, references/answering.lib). While the circuit runs, ngspice says at each step what stands on the pins and
//! how far it means to go; the chip (crates/bp-avr) runs that far, and the step ends where a pin of it changes.
use bp_avr::{screen::Screen, Avr, Wire};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The clock of an Arduino Uno, Hz.
const HZ: f64 = 16e6;
/// The chip runs from here (the brown-out level an Uno is set to, 2.7 V), this long after its supply came, s (its longest start-up, 65 ms).
const RUNS: f64 = 2.7;
const STARTS: f64 = 0.065;
/// Changes of its pins closer together than this are one, s; and the step after one, s, from which ngspice's own grow again.
const ONE: f64 = 2e-6;
const AFTER: f64 = 2e-6;
/// The most a pin bears, A (absolute maximum ratings).
pub const PIN_MOST: f64 = 0.04;

/// The models whose pins the hub moves: `mcu` or a screen by its address.
fn model(name: &str) -> Option<Option<u8>> { match name { "mcu_atmega328p" => Some(None), "screen_ssd1306_3c" => Some(Some(0x3c)), "screen_ssd1306_3d" => Some(Some(0x3d)), _ => None } }
/// A program as a case names it: `{U1: "firmware/blink.hex"}` or `{U1: {file, mhz}}`.
pub fn programs(op: &Value, read: impl Fn(&str) -> Result<String, String>) -> Result<BTreeMap<String, (Vec<u8>, f64)>, String> {
    if op["programs"].is_null() { return Ok(Default::default()) }
    op["programs"].as_object().ok_or("programs is {part: file.hex}, e.g. {\"U1\": \"firmware/blink.hex\"}")?.iter().map(|(r, p)| {
        let file = p.as_str().or_else(|| p["file"].as_str()).ok_or_else(|| format!("programs: {r} names no file"))?;
        let mhz = if p["mhz"].is_null() { HZ / 1e6 } else { p["mhz"].as_f64().filter(|m| (0.03..=20.0).contains(m)).ok_or_else(|| format!("programs: {r}: mhz is 0.03 to 20"))? };
        let text = read(file)?;
        Ok((r.clone(), (bp_avr::hex(&text).map_err(|e| format!("{file}: {e}"))?, mhz * 1e6)))
    }).collect()
}

/// The chips and screens of a netlist, as livesim's process takes them, and the sources that move their pins. `at`: where a node's volts are read.
pub fn found(lines: &[String], programs: &BTreeMap<String, (Vec<u8>, f64)>, mut at: impl FnMut(String) -> usize) -> (Vec<Value>, Vec<String>) {
    use base64::Engine;
    let (mut pins, mut deep) = (BTreeMap::<String, Vec<String>>::new(), 0);
    for l in lines {
        let low = l.trim().to_ascii_lowercase();
        let w: Vec<&str> = low.split_whitespace().collect();
        if w.first() == Some(&".subckt") { deep += 1; if deep == 1 && w.len() > 2 && model(w[1]).is_some() { pins.insert(w[1].into(), w[2..].iter().map(|s| s.to_string()).collect()); } } else if w.first() == Some(&".ends") { deep -= 1 }
    }
    // (a pin is behind its ammeter: a net is what a source of 0 V joins)
    let mut net = BTreeMap::<String, String>::new();
    for l in lines {
        let low = l.trim().to_ascii_lowercase();
        let w: Vec<&str> = low.split_whitespace().collect();
        if w.len() == 5 && w[0].starts_with("vcase_") && w[3] == "dc" && w[4] == "0" { net.insert(w[2].into(), w[1].into()); }
    }
    let on = |n: &str| net.get(n).cloned().unwrap_or_else(|| n.to_string());
    let (mut out, mut drives) = (vec![], vec![]);
    for l in lines {
        let low = l.trim().to_ascii_lowercase();
        let w: Vec<&str> = low.split_whitespace().collect();
        if !low.starts_with('x') { continue }
        let Some((i, address)) = w.iter().enumerate().skip(1).rev().find_map(|(i, n)| Some((i, model(n)?))) else { continue };
        let Some(names) = pins.get(w[i]).filter(|n| n.len() == i - 1) else { continue };
        let name = l.split_whitespace().next().unwrap_or("");
        let part = if name[1..].starts_with(|c: char| c.is_ascii_alphabetic()) { &name[1..] } else { name };
        let node: BTreeMap<&str, &str> = names.iter().map(String::as_str).zip(w[1..i].iter().copied()).collect();
        let mut volts = |n: &str| node.get(n).filter(|n| **n != "0" && **n != "gnd").map(|n| at(n.to_string()));
        let mut drive = |n: &str| { drives.push(format!("Vchip{} {}.{n} 0 dc 0 external", drives.len(), w[0])); drives.len() - 1 };
        out.push(match address {
            Some(a) => json!({"ref": part, "address": a, "vcc": volts("vin"), "gnd": volts("vss"), "bus": [on(node["sda"]), on(node["scl"])], "on": drive("chip_on")}),
            None => {
                let Some((program, hz)) = programs.get(part) else { continue };
                let mut io = vec![];
                for (p, letter, bits) in [(0, 'b', 8), (1, 'c', 6), (2, 'd', 8)] { for bit in 0..bits {
                    let n = format!("p{letter}{bit}");
                    // (a pin KiCad has on no net has nothing to move or to hear)
                    if node.get(n.as_str()).is_none_or(|n| n.contains("unconnected-") || n.starts_with("nc-")) { continue }
                    io.push(json!([p, bit, volts(&n), drive(&format!("chip_{n}"))]));
                } }
                json!({"ref": part, "hz": hz, "program": base64::engine::general_purpose::STANDARD.encode(program), "vcc": volts("vcc"), "gnd": volts("vss"), "avcc": volts("avcc"), "aref": volts("aref"), "io": io,
                    "wires": [volts("pc4"), volts("pc5")], "bus": [on(node["pc4"]), on(node["pc5"])], "on": drive("chip_on")})
            }
        });
    }
    (out, drives)
}

// ---- in the process that runs the circuit

type Glass = Arc<Mutex<(Screen, bool)>>;
/// The screens on a chip's bus.
struct Bus { screens: Vec<Glass>, /** the one that answered to its address */ with: Option<usize> }
impl Wire for Bus {
    fn start(&mut self, address: u8, read: bool) -> bool {
        self.with = self.screens.iter().position(|s| { let s = s.lock().unwrap(); s.1 && s.0.address == address }).filter(|_| !read);
        if let Some(n) = self.with { self.screens[n].lock().unwrap().0.start() }
        self.with.is_some()
    }
    fn write(&mut self, v: u8) -> bool { let Some(n) = self.with else { return false }; let mut s = self.screens[n].lock().unwrap(); if s.1 { s.0.write(v) } s.1 }
    fn read(&mut self) -> u8 { 0xff }
    fn stop(&mut self) { self.with = None }
}
struct Shown { name: String, vcc: Option<usize>, gnd: Option<usize>, on: usize, glass: Glass }
struct Chip { name: String, avr: Avr, hz: f64, vcc: Option<usize>, gnd: Option<usize>, avcc: Option<usize>, aref: Option<usize>, io: Vec<(usize, u8, Option<usize>, usize)>, wires: [Option<usize>; 2], on: usize,
    /** the time its cycle 0 was at; none: it has no supply */ from: Option<f64>, line: String, last: String }
/// Every chip and screen of a circuit, and what they put on their sources: what it was, what it is, and the time from which it is.
#[derive(Default)]
pub struct Chips { chips: Vec<Chip>, shown: Vec<Shown>, put: Vec<(f64, f64, f64)>, /** a change still to come */ next: Option<f64> }

impl Chips {
    pub fn new(of: &Value) -> Chips {
        use base64::Engine;
        let n = |v: &Value| v.as_u64().map(|v| v as usize);
        let mut all = Chips::default();
        let list: Vec<&Value> = of.as_array().into_iter().flatten().collect();
        for s in list.iter().filter(|s| s["address"].is_u64()) {
            all.shown.push(Shown { name: s["ref"].as_str().unwrap_or("").into(), vcc: n(&s["vcc"]), gnd: n(&s["gnd"]), on: n(&s["on"]).unwrap_or(0), glass: Arc::new(Mutex::new((Screen::new(s["address"].as_u64().unwrap_or(0) as u8), false))) });
        }
        for c in list.iter().filter(|c| c["program"].is_string()) {
            // (on its bus: what is on the same two nets)
            let mine = list.iter().filter(|s| s["address"].is_u64()).zip(&all.shown).filter(|(s, _)| s["bus"] == c["bus"]);
            let bus = Bus { screens: mine.map(|(_, s)| s.glass.clone()).collect(), with: None };
            let program = base64::engine::general_purpose::STANDARD.decode(c["program"].as_str().unwrap_or("")).unwrap_or_default();
            all.chips.push(Chip { name: c["ref"].as_str().unwrap_or("").into(), avr: Avr::new(&program, Box::new(bus)), hz: c["hz"].as_f64().unwrap_or(HZ), vcc: n(&c["vcc"]), gnd: n(&c["gnd"]), avcc: n(&c["avcc"]), aref: n(&c["aref"]), on: n(&c["on"]).unwrap_or(0), wires: [n(&c["wires"][0]), n(&c["wires"][1])],
                io: c["io"].as_array().into_iter().flatten().map(|p| (p[0].as_u64().unwrap_or(0) as usize, p[1].as_u64().unwrap_or(0) as u8, n(&p[2]), n(&p[3]).unwrap_or(0))).collect(), from: None, line: String::new(), last: String::new() });
        }
        let most = all.chips.iter().flat_map(|c| c.io.iter().map(|p| p.3).chain([c.on])).chain(all.shown.iter().map(|s| s.on)).max().map_or(0, |m| m + 1);
        all.put = vec![(0.0, 0.0, 0.0); most];
        all
    }
    pub fn is_empty(&self) -> bool { self.chips.is_empty() && self.shown.is_empty() }
    /// What a source is at a time.
    pub fn drive(&self, n: usize, t: f64) -> f64 { self.put.get(n).map_or(0.0, |(was, is, from)| if t > *from { *is } else { *was }) }
    fn set(&mut self, n: usize, to: f64, from: f64) { let p = &mut self.put[n]; if p.1 != to { *p = (p.1, to, from) } }
    /// From the step that stands at `t`, with the volts `y` of what is read, to how far the next may go.
    pub fn run(&mut self, t: f64, step: f64, y: &[f64]) -> f64 {
        // (a change is stepped to exactly, and the first step after it is short)
        if let Some(next) = self.next { if t < next - 1e-9 { return step.min(next - t) } }
        let mut to = if self.next.take().is_some() { step.min(AFTER) } else { step };
        let v = |n: Option<usize>| n.and_then(|n| y.get(n)).copied().unwrap_or(0.0);
        for i in 0..self.shown.len() {
            let s = &self.shown[i];
            let (fed, lit) = { let mut g = s.glass.lock().unwrap(); let fed = v(s.vcc) - v(s.gnd) > RUNS; if fed != g.1 { g.0.reset(); g.1 = fed } (fed, g.0.lit()) };
            let on = s.on;
            self.set(on, f64::from(u8::from(fed && lit)), t);
        }
        let mut change: Option<f64> = None;
        for i in 0..self.chips.len() {
            let c = &mut self.chips[i];
            let (gnd, supply) = (v(c.gnd), v(c.vcc) - v(c.gnd));
            if supply < RUNS {
                if c.from.take().is_some() { let (on, io): (usize, Vec<usize>) = (c.on, c.io.iter().map(|p| p.3).collect()); self.set(on, 0.0, t); for p in io { self.set(p, 0.0, t) } to = to.min(AFTER) }
                continue
            }
            let from = match c.from { Some(f) => f, None => { c.avr.reset(); c.avr.cycles = 0; c.line.clear(); c.last.clear(); c.from = Some(t + STARTS); t + STARTS } };
            let cycle = |at: f64| ((at - from) * c.hz).max(0.0) as u64;
            let end = cycle(t + to);
            // (what a pin hears: high from 0.6 of the supply, low from 0.3, between them what it heard before)
            let mut level = c.avr.level;
            for (p, bit, at, _) in &c.io { let x = (v(*at) - gnd) / supply; if x > 0.6 { level[*p] |= 1 << bit } else if x < 0.3 { level[*p] &= !(1 << bit) } if *p == 1 { c.avr.analog[usize::from(*bit)] = v(*at) - gnd } }
            c.avr.supply = v(c.avcc) - gnd; c.avr.aref = v(c.aref) - gnd;
            c.avr.wire_up = c.wires.iter().all(|w| (v(*w) - gnd) / supply > 0.7);
            if c.avr.cycles < end {
                c.avr.hear(level);
                while c.avr.cycles < end {
                    c.avr.run(end);
                    if !c.avr.changed { break }
                    let at = from + c.avr.cycles as f64 / c.hz;
                    let whole = c.avr.cycles + (ONE * c.hz) as u64;
                    while c.avr.cycles < whole { c.avr.run(whole) }
                    // (a pin that is another one only for less than that has not changed)
                    if c.io.iter().any(|p| code(&c.avr, p.0, p.1) != self.put[p.3].1) { change = Some(change.map_or(at, |b: f64| b.min(at)).max(t)); break }
                }
                for b in c.avr.said.drain(..) { match b { b'\n' => { let l = std::mem::take(&mut c.line); if !l.trim().is_empty() { c.last = l.trim().to_string() } } b' '..=b'~' if c.line.len() < 80 => c.line.push(b as char), _ => {} } }
            }
        }
        let from = change.unwrap_or(t);
        for i in 0..self.chips.len() {
            if self.chips[i].from.is_none() { continue }
            let c = &self.chips[i];
            let io: Vec<(usize, f64)> = c.io.iter().map(|p| (p.3, code(&c.avr, p.0, p.1))).chain([(c.on, f64::from(u8::from(t >= c.from.unwrap_or(t))))]).collect();
            for (n, to) in io { self.set(n, to, from) }
        }
        match change { Some(at) if at - t > 1e-7 => { self.next = Some(at); to.min(at - t) } Some(_) => to.min(AFTER), None => to }
    }
    /// What each does, for a picture: a chip's state (0 no supply, 1 at work, 3 lost: it met what is no instruction) and the last line it said over its
    /// serial port; a screen's (0 no supply, 1 dark, 2 showing), its picture and how bright it is set.
    pub fn told(&self) -> Value {
        use base64::Engine;
        let mut out = serde_json::Map::new();
        for c in &self.chips { out.insert(c.name.clone(), json!({"is": "mcu", "at": if c.from.is_none() { 0 } else if c.avr.lost.is_some() { 3 } else { 1 }, "says": if c.from.is_some() { &c.last } else { "" }})); }
        for s in &self.shown {
            let g = s.glass.lock().unwrap();
            let on = g.1 && g.0.lit();
            out.insert(s.name.clone(), json!({"is": "screen", "at": if !g.1 { 0 } else if on { 2 } else { 1 }, "level": f64::from(g.0.contrast) / 255.0, "dots": if on { base64::engine::general_purpose::STANDARD.encode(g.0.picture()) } else { String::new() }}));
        }
        Value::Object(out)
    }
}
/// What a pin does, as its source tells its model: 0 let go, 1 held up by its own resistor, 2 low, 3 high.
fn code(a: &Avr, port: usize, bit: u8) -> f64 { let on = |v: [u8; 3]| v[port] >> bit & 1 == 1; match (on(a.ddr), on(a.port)) { (false, false) => 0.0, (false, true) => 1.0, (true, false) => 2.0, (true, true) => 3.0 } }

// ---- on the board

/// Where the picture is on the screens whose footprint is known, from its pads 1 and 8: the footprint, how far apart those are, and the glass's left, top,
/// right and bottom from pad 1, mm, as KiCad's footprint draws it.
const GLASS: [(&str, f64, [f64; 4]); 2] = [("Adafruit_SSD1306", 17.78, [-5.588, 5.588, 23.368, 20.066]), ("Adafruit_SSD1306_No_Mounting_Holes", 17.78, [-5.588, 5.588, 23.368, 20.066])];
/// `{ref, at: [x, y], across: [x, y], down: [x, y], back, wide, tall}`: the corner its picture begins at and its two sides, mm on the board.
pub fn screens(b: &super::formal::extract::Pcb, case: &Value) -> Vec<Value> {
    case["live"]["chips"].as_array().into_iter().flatten().filter(|c| c["address"].is_u64()).filter_map(|c| {
        let r = c["ref"].as_str()?;
        let i = b.refs.iter().position(|x| x == r)?;
        let print = b.prints.get(i)?;
        let (_, long, g) = GLASS.iter().find(|g| print.rsplit(':').next() == Some(g.0))?;
        let pad = |n: &str| b.pads.iter().find(|p| p.name == format!("{r}.{n}")).map(|p| (p.centre.x as f64 / 1e6, p.centre.y as f64 / 1e6));
        let (a, z) = (pad("1")?, pad("8")?);
        let x = ((z.0 - a.0) / long, (z.1 - a.1) / long);
        // (from behind, a footprint is seen mirrored)
        let back = b.model.boxes.iter().any(|x| x.id == i && x.z0 < 0);
        let y = if back { (x.1, -x.0) } else { (-x.1, x.0) };
        let to = |u: f64, v: f64| [a.0 + x.0 * u + y.0 * v, a.1 + x.1 * u + y.1 * v];
        let side = |d: (f64, f64), n: f64| [d.0 * n, d.1 * n];
        Some(json!({"ref": r, "at": to(g[0], g[1]), "across": side(x, g[2] - g[0]), "down": side(y, g[3] - g[1]), "back": back, "wide": 128, "tall": 64}))
    }).collect()
}

#[cfg(test)]
#[path = "chips_tests.rs"]
mod tests;
