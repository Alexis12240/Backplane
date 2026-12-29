//! The parts as bodies of their own in the board's temperature (thermal.rs, docs/kicad-thermal.md "The parts"): what a part is made of by its
//! kind, its size, the ways its heat has into the board, and the typical temperature over which its kind is known to fail. The kind is read
//! from the footprint's name, else from the reference's letters. The numbers are typical ones, not a part's own
//! datasheet's; docs/kicad-thermal.md ("Sources") says where each is from, and which are assumed.
use super::super::copper::pad_ring;
use super::super::formal::extract::Pcb;
use super::super::pcb3d::{geom::{self, Pt, Ring}, Footprint, Side};
use super::{spread, Spot, K_CU};
use std::collections::HashMap;

/// How many layers a body is cut into, from the board up.
pub const TALL: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Electrolytic, Tantalum, Ceramic, Film, Resistor, Magnetic, Plastic, Crystal, Power, Tube, Chip }
/// What a kind is made of. `up`: W/mK from the board to its top. `holds`: J/m³K, all of it together. `core`: its leads reach the heart of it
/// (a frame, a foil, end caps), not only its underside. `fails`: °C, typical, from where its kind is known to fail; none when that is not
/// known of the kind.
pub struct Stuff { pub up: f64, pub holds: f64, pub core: bool, pub fails: Option<f64> }

/// Moulding compound, W/mK (TI SPRA953).
const MOULD: f64 = 0.9;
impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Electrolytic => "electrolytic", Kind::Tantalum => "tantalum", Kind::Ceramic => "ceramic", Kind::Film => "film", Kind::Resistor => "resistor", Kind::Magnetic => "magnetic",
            Kind::Plastic => "plastic", Kind::Crystal => "crystal", Kind::Power => "power", Kind::Tube => "tube", Kind::Chip => "chip",
        }
    }
    /// By the footprint's name (`Capacitor_THT:CP_Radial_D10.0mm_P5.00mm`), and by the reference when the name says nothing.
    pub fn of(name: &str, reference: &str) -> Kind {
        let n = name.to_ascii_lowercase();
        let own = n.rsplit(':').next().unwrap_or("");
        let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
        let starts = |w: &[&str]| w.iter().any(|w| own.starts_with(w));
        if has(&["tantal", "cp_eia"]) { return Kind::Tantalum }
        if starts(&["cp_"]) || has(&["electrolytic"]) { return Kind::Electrolytic }
        if has(&["connector", "terminalblock", "terminal_block", "relay", "button_switch", "socket_strip", "fuseholder", "pinheader", "pinsocket", "potentiometer", "altech", "phoenix"]) { return Kind::Plastic }
        if starts(&["c_rect", "c_axial"]) { return Kind::Film }
        if starts(&["c_"]) { return Kind::Ceramic }
        if starts(&["r_"]) || has(&["resistor"]) { return Kind::Resistor }
        if starts(&["l_"]) || has(&["inductor", "transformer", "ferrite", "choke"]) { return Kind::Magnetic }
        if has(&["crystal", "oscillator"]) { return Kind::Crystal }
        if has(&["valve", "tube"]) { return Kind::Tube }
        // (a TO-3 has a tab's mass of metal; a TO-39 is a small can)
        let to3 = own.split_once("to-3").is_some_and(|x| !x.1.starts_with(|c: char| c.is_ascii_digit()));
        if to3 || has(&["to-220", "to-247", "to-252", "to-263", "to-218", "to-264", "sot-223", "dpak", "ddpak"]) { return Kind::Power }
        if own.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.starts_with("led")) || has(&["package_", "diode", "led_smd:", "led_tht:", "sot-", "soic", "qfn", "qfp", "dip-", "to-92"]) { return Kind::Chip }
        match reference.trim_end_matches(|c: char| !c.is_ascii_alphabetic()).to_ascii_uppercase().as_str() {
            "C" => Kind::Ceramic, "R" | "RN" => Kind::Resistor, "L" | "T" | "FB" => Kind::Magnetic, "J" | "P" | "K" | "SW" | "CN" => Kind::Plastic, "Y" | "X" => Kind::Crystal, _ => Kind::Chip,
        }
    }
    pub fn stuff(self) -> Stuff {
        let s = |up, holds, core, fails| Stuff { up, holds, core, fails };
        match self {
            // the foil goes from end to end of the winding: 100 W/mK along it (Cornell Dubilier). 85 °C: the lower of the usual ratings; life halves every 10 °C
            Kind::Electrolytic => s(100.0, 2.6e6, true, Some(85.0)),
            // over 85 °C it no longer stands its rated volts (Vishay 40246)
            Kind::Tantalum => s(3.0, 2.7e6, true, Some(85.0)),
            // barium titanate: 2.9 W/mK, 450 J/kgK (Murata); X7R and C0G go to 125 °C (KEMET)
            Kind::Ceramic => s(2.9, 2.6e6, false, Some(125.0)),
            Kind::Film => s(0.3, 1.7e6, true, None),
            // alumina: 25 W/mK, 800 J/kgK at 3850 kg/m³ (CoorsTek); a thick film stands 155 °C (Vishay CRCW)
            Kind::Resistor => s(25.0, 3.1e6, true, Some(155.0)),
            // ferrite: 3.5 to 4.3 W/mK, 1050 J/kgK at 4700 kg/m³ (Fair-Rite), with copper wire
            Kind::Magnetic => s(4.0, 4.2e6, true, None),
            // PBT or nylon, with the contacts' brass in what it holds; nylon 66 stands 105 °C for long (WAGO, UL 746C)
            Kind::Plastic => s(0.3, 2.0e6, true, Some(105.0)),
            Kind::Crystal => s(15.0, 2.6e6, false, None),
            // mostly the copper of the tab; 125 °C is the most the makers advise for a silicon regulator's inside (TI UA78)
            Kind::Power => s(150.0, 2.9e6, true, Some(125.0)),
            Kind::Tube => s(1.0, 0.6e6, true, None),
            // moulding compound (900 J/kgK at 1835 kg/m³, OSTI 1328167) and a copper frame; 125 °C as above
            Kind::Chip => s(MOULD, 1.8e6, true, Some(125.0)),
        }
    }
    /// How tall a body of this kind is, mm, when no 3D model says: from the short side of its outline.
    fn guess(self, short: f64) -> f64 {
        match self {
            Kind::Electrolytic => short * 1.2, Kind::Tube => short * 2.0, Kind::Plastic => short.min(10.0), Kind::Film | Kind::Magnetic => short, Kind::Crystal => short.min(3.5),
            Kind::Power => short.min(4.5), Kind::Resistor | Kind::Ceramic | Kind::Tantalum => short * 0.6, Kind::Chip => (short * 0.4).min(3.5),
        }.max(0.3)
    }
}

/// A 3D model's size as it stands on the board, mm: its sides, how far it rises, and its volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size { pub sides: (f64, f64), pub high: f64, pub volume: f64 }

/// A way for heat between a layer of a body and a point of the board, W/K.
#[derive(Clone, Copy, Debug)]
pub struct Way { pub from: usize, pub layer: usize, pub at: Pt, pub wk: f64 }
/// A part on the board. `base`: the outline it covers; `area` mm² of a cut through it, `round` mm about it, `high` mm. `sized`: by its 3D model.
#[derive(Clone, Debug)]
pub struct Part { pub name: String, pub kind: Kind, pub back: bool, pub base: Ring, pub area: f64, pub round: f64, pub high: f64, pub sized: bool, pub watts: f64, pub ways: Vec<Way> }

/// Solder and the spread behind it, W/m²K; the air under a body that stands on its leads or lies on its pads.
const JOINT: f64 = 4e4;
const UNDER: f64 = 120.0;
/// Leads: bent sheet beside a body (its thickness and way, mm), and wire through the board (its share of the pad, its way under the body and along it).
const SHEET: (f64, f64) = (0.15, 1.5);
const WIRE: (f64, f64) = (0.45, 2.0);
/// Between a chip's frame and each of its leads is moulding compound: how far (mm), and how much wider than the pad the two face each other.
/// Set so that an 8-pin SOIC has the 68 K/W from its inside to the board of TI's LM358 (RθJB 67.9).
const APART: (f64, f64) = (0.115, 2.5);
/// Lead alloys are not pure copper, and many are steel under it.
const K_LEAD: f64 = 0.5 * K_CU;

impl Part {
    /// J/K of one layer.
    pub fn holds(&self) -> f64 { self.kind.stuff().holds * self.area * self.high * 1e-9 / TALL as f64 }
    /// W/K between two layers.
    pub fn between(&self) -> f64 { self.kind.stuff().up * self.area * 1e-6 / (self.high * 1e-3 / TALL as f64) }
    /// W/K of a layer to the air, with `h` W/m²K: its sides, and the top one's top, which the heat reaches through half of it.
    pub fn gives(&self, layer: usize, h: f64) -> f64 {
        let side = h * self.round * self.high * 1e-6 / TALL as f64;
        if layer + 1 < TALL { return side }
        side + 1.0 / (1.0 / (h * self.area * 1e-6) + 0.5 / self.between())
    }
    /// Where its own heat arises: in the middle of a chip or a contact, all through the others.
    pub fn heat(&self) -> [f64; TALL] {
        if matches!(self.kind, Kind::Chip | Kind::Power | Kind::Plastic | Kind::Tube) { let mut w = [0.0; TALL]; (w[TALL / 2 - 1], w[TALL / 2]) = (self.watts / 2.0, self.watts / 2.0); w } else { [self.watts / TALL as f64; TALL] }
    }
    /// °C over which its kind is known to fail.
    pub fn fails(&self) -> Option<f64> { self.kind.stuff().fails }
}

/// A chip's lead by its own way and by the moulding compound that keeps it from the frame.
pub fn through_mould(lead: f64, pad: f64) -> f64 { 1.0 / (1.0 / lead + APART.0 / (MOULD * pad * APART.1 * SHEET.0 * 1e-3)) }

/// The parts of the board that have a body: those with pads and an outline. `sizes`: what the 3D models say, by reference.
pub fn parts(b: &Pcb, prints: &[Footprint], sizes: &HashMap<String, Size>, watts: &HashMap<&str, f64>) -> Vec<Part> {
    let last = b.layers.len() - 1;
    let mut pads: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, p) in b.pads.iter().enumerate() { if let Some((r, _)) = p.name.rsplit_once('.') { pads.entry(r).or_default().push(i) } }
    let mut out: Vec<Part> = vec![];
    for fp in prints {
        let Some(mine) = pads.get(fp.reference.as_str()).filter(|_| !fp.dnp && !fp.reference.is_empty()) else { continue };
        let own = fp.name.to_ascii_lowercase();
        if ["mountinghole", "testpoint", "jumper", "fiducial", "nettie"].iter().any(|w| own.contains(w)) || out.iter().any(|p| p.name == fp.reference) { continue }
        let Some(b0) = geom::outline(fp) else { continue };
        let (w, l) = (b0[2] - b0[0], b0[3] - b0[1]);
        let kind = Kind::of(&fp.name, &fp.reference);
        let (back, size) = (fp.side == Side::Bottom, sizes.get(&fp.reference).filter(|s| s.high > 0.05 && s.volume > 0.0));
        let (area, round, high) = match size {
            // a cut through a body that is not a box is smaller than its box, and so is the way about it
            Some(s) => { let whole = s.sides.0 * s.sides.1; let area = (s.volume / s.high).clamp(whole * 0.15, whole); (area, 2.0 * (s.sides.0 + s.sides.1) * (area / whole).sqrt(), s.high) }
            None => (w * l, 2.0 * (w + l), kind.guess(w.min(l))),
        };
        let base = vec![[b0[0], b0[1]], [b0[2], b0[1]], [b0[2], b0[3]], [b0[0], b0[3]]];
        let mut p = Part { name: fp.reference.clone(), kind, back, base, area, round, high, sized: size.is_some(), watts: watts.get(fp.reference.as_str()).copied().unwrap_or(0.0), ways: vec![] };
        let heart = if kind.stuff().core { TALL / 2 } else { 0 };
        let (face, half) = (if back { last } else { 0 }, 0.5 / p.between());
        for i in mine {
            let (pad, ring) = (&b.pads[*i], pad_ring(&b.pads[*i]));
            let q = &b.model.board.pads[pad.pad];
            let (short, sheet) = (pad.size.0.min(pad.size.1) as f64 / 1e6, geom::area2(&ring).abs() / 2.0);
            let c = [pad.centre.x as f64 / 1e6, pad.centre.y as f64 / 1e6];
            let within = b0[0] < c[0] && c[0] < b0[2] && b0[1] < c[1] && c[1] < b0[3];
            let (from, wk, layer) = if last > 0 && q.l0 == 0 && q.l1 == last {
                let d = (short * WIRE.0).clamp(0.3, 1.6);
                // a lead that comes out beside the body has that way to go too
                let off = (b0[0] - c[0]).max(c[0] - b0[2]).max(b0[1] - c[1]).max(c[1] - b0[3]).max(0.0);
                (heart, K_LEAD * std::f64::consts::FRAC_PI_4 * d * d * 1e-3 / (WIRE.1 + off), face)
            } else if q.l0 != face && q.l1 != face { continue }
            else if within { let g = JOINT * sheet * 1e-6; if matches!(kind, Kind::Chip | Kind::Power) { (heart, g, face) } else { (0, 1.0 / (1.0 / g + half), face) } }
            else { (heart, K_LEAD * short * SHEET.0 * 1e-3 / SHEET.1, face) };
            let wk = if kind == Kind::Chip && !(within && layer == face && from == heart && !(q.l0 == 0 && q.l1 == last)) { through_mould(wk, short) } else { wk };
            let points = spread(&ring, 0.25);
            p.ways.extend(points.iter().map(|at| Way { from, layer, at: *at, wk: wk / points.len() as f64 }));
        }
        if p.ways.is_empty() { continue }
        let points = spread(&p.base, (w.max(l) / 12.0).max(0.25));
        let under = 1.0 / (1.0 / (UNDER * area * 1e-6) + half);
        p.ways.extend(points.iter().map(|at| Way { from: 0, layer: face, at: *at, wk: under / points.len() as f64 }));
        out.push(p);
    }
    out
}
/// The watts of parts that have no body, at their pads.
pub fn bare(b: &Pcb, parts: &[Part], ask: &[(String, f64)]) -> Vec<Spot> { ask.iter().filter(|a| !parts.iter().any(|p| p.name == a.0)).filter_map(|(n, w)| super::part_spots(b, n, *w)).flatten().collect() }
