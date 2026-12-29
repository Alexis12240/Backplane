//! What a part model's surfaces are made of, for the 3D views to light them by: a model file says colours only, so a yellow film capacitor
//! would shine as gold and a grey connector as steel. Read from each colour, the kind of part (its model's file name, else its reference) and
//! where in the model the colour is. A look is how a surface takes light, for the eye only: no calculation reads it.
//!
//! On the wire (`plot::part_frame`'s `looks`): for each colour of the model its four bytes and its look's two, little-endian. A look's bits, from
//! the top: roughness 5, metal 3, clear coat 3, grain 2, light let through 3; 0 is not said, and the app goes by the colour.
use super::super::glb::Tri3;
use super::super::thermal::bodies::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff { Tin, Steel, Gold, Copper, Aluminium, Mould, Plastic, Sleeve, Dipped, Ceramic, Ferrite, Glass, Lens, Ink, Mask }
impl Stuff {
    /// roughness, metal, coat, grain (0 to 3), light let through
    fn numbers(self) -> (f32, f32, f32, u16, f32) {
        match self {
            Stuff::Tin => (0.29, 1.0, 0.0, 0, 0.0),
            Stuff::Steel => (0.42, 1.0, 0.0, 0, 0.0),
            Stuff::Gold => (0.23, 1.0, 0.0, 0, 0.0),
            Stuff::Copper => (0.29, 1.0, 0.0, 0, 0.0),
            Stuff::Aluminium => (0.36, 1.0, 0.0, 0, 0.0),
            Stuff::Mould => (0.65, 0.0, 0.0, 3, 0.0),
            Stuff::Plastic => (0.52, 0.0, 0.15, 2, 0.0),
            Stuff::Sleeve => (0.36, 0.0, 0.57, 0, 0.0),
            Stuff::Dipped => (0.32, 0.0, 0.86, 1, 0.0),
            Stuff::Ceramic => (0.48, 0.0, 0.29, 1, 0.0),
            Stuff::Ferrite => (0.84, 0.0, 0.0, 3, 0.0),
            Stuff::Glass => (0.10, 0.0, 1.0, 0, 0.43),
            Stuff::Lens => (0.13, 0.0, 1.0, 0, 0.86),
            Stuff::Ink => (0.87, 0.0, 0.0, 0, 0.0),
            Stuff::Mask => (0.26, 0.0, 1.0, 0, 0.0),
        }
    }
    pub fn bits(self) -> u16 {
        let (rough, metal, coat, grain, through) = self.numbers();
        let q = |v: f32, top: f32| (v * top).round() as u16;
        q(rough, 31.0) << 11 | q(metal, 7.0) << 8 | q(coat, 7.0) << 5 | grain << 3 | q(through, 7.0)
    }
    fn metal(self) -> bool { self.numbers().1 > 0.0 }
}

/// The colours KiCad's own part models are drawn in (the diffuseColor of its library's VRML files, sRGB), and what each names there.
const LIBRARY: &[([f32; 3], Stuff)] = &[
    ([0.824, 0.820, 0.781], Stuff::Tin), ([0.859, 0.738, 0.496], Stuff::Gold), ([0.298, 0.298, 0.298], Stuff::Steel), ([0.50754, 0.50754, 0.50754], Stuff::Steel),
    ([0.372, 0.372, 0.372], Stuff::Aluminium), ([0.714, 0.4284, 0.18144], Stuff::Copper), ([0.7038, 0.27048, 0.0828], Stuff::Copper),
    ([0.148, 0.145, 0.145], Stuff::Mould), ([0.250, 0.262, 0.281], Stuff::Mould), ([0.082, 0.086, 0.094], Stuff::Dipped), ([0.273, 0.273, 0.273], Stuff::Ceramic),
    ([0.379, 0.270, 0.215], Stuff::Ceramic), ([0.578, 0.336, 0.352], Stuff::Ceramic), ([0.883, 0.711, 0.492], Stuff::Dipped),
    ([0.137, 0.402, 0.727], Stuff::Plastic), ([0.340, 0.680, 0.445], Stuff::Plastic), ([0.809, 0.426, 0.148], Stuff::Plastic), ([0.700, 0.100, 0.050], Stuff::Plastic),
    ([0.832, 0.680, 0.066], Stuff::Plastic), ([0.895, 0.891, 0.813], Stuff::Plastic), ([0.691, 0.664, 0.598], Stuff::Ink),
    ([0.0, 0.631, 0.749], Stuff::Glass), ([0.400, 0.442, 0.458], Stuff::Glass), ([0.572, 0.582, 0.584], Stuff::Glass),
    ([0.07, 0.30, 0.12], Stuff::Mask), ([0.07, 0.12, 0.30], Stuff::Mask),
];
fn linear(c: f32) -> f32 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn chan(c: u32) -> [f32; 3] { [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0) }
/// The library's colour this one is: the wire's own number, or one off where a step is less than the eye tells (a dark's steps are not).
fn library(c: [f32; 3]) -> Option<Stuff> {
    LIBRARY.iter().find(|(l, _)| (0..3).all(|k| { let want = (linear(l[k]) * 255.0).round(); (want - c[k] * 255.0).abs() < if want > 20.0 { 1.5 } else { 0.5 } })).map(|x| x.1)
}

/// Which metal a colour can be, by the light metals give back: grey, gold (green over half of the red, blue well under the green) or copper. A
/// paint's yellow or orange has hardly any blue, which no metal has.
fn metal(c: [f32; 3]) -> Option<Stuff> {
    let [r, g, b] = c;
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if hi - lo < hi * 0.18 && lo > 0.10 && lo < 0.86 { return Some(if lo > 0.4 { Stuff::Tin } else { Stuff::Steel }) }
    if r > 0.25 && g > r * 0.55 && g < r && b > g * 0.18 && b < g * 0.72 { return Some(Stuff::Gold) }
    if r > 0.25 && g > r * 0.22 && g <= r * 0.55 && b > g * 0.25 && b < g * 0.9 { return Some(Stuff::Copper) }
    None
}
/// What a coating or a body of this kind of part is, when its colour is no metal's.
fn body(kind: Kind, led: bool, c: [f32; 3]) -> Stuff {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let coloured = hi - lo > (hi * 0.35).max(0.03);
    match kind {
        _ if led && (coloured || lo > 0.4) => Stuff::Lens,
        Kind::Electrolytic => Stuff::Sleeve,
        // a chip capacitor is bare, brown to beige; a leaded one is dipped in a bright paint
        Kind::Ceramic => if coloured && c[0] > 0.3 && c[2] < c[0] * 0.25 || c[2] > c[0] { Stuff::Dipped } else { Stuff::Ceramic },
        // a chip resistor's body is white alumina
        Kind::Resistor if !coloured && lo > 0.4 => Stuff::Ceramic,
        Kind::Film | Kind::Resistor => Stuff::Dipped,
        Kind::Tantalum | Kind::Chip | Kind::Power => if coloured { Stuff::Plastic } else { Stuff::Mould },
        Kind::Magnetic => if coloured { Stuff::Plastic } else { Stuff::Ferrite },
        Kind::Tube => if hi < 0.12 { Stuff::Plastic } else { Stuff::Glass },
        Kind::Plastic | Kind::Crystal => Stuff::Plastic,
    }
}

/// Each colour of a model and what it is made of. `file`: the model's file name without its folder and ending; `reference`: a part drawn with it.
pub fn of(ts: &[Tri3], file: &str, reference: &str) -> Vec<(u32, Stuff)> {
    struct Seen { color: u32, area: f32, low: f32 }
    let mut seen: Vec<Seen> = vec![];
    for t in ts {
        let at = match seen.iter().position(|s| s.color == t.color) { Some(i) => i, None => { seen.push(Seen { color: t.color, area: 0.0, low: f32::MAX }); seen.len() - 1 } };
        let (u, v): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| t.b[k] - t.a[k]), std::array::from_fn(|k| t.c[k] - t.a[k]));
        let x = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        seen[at].area += x.iter().map(|x| x * x).sum::<f32>().sqrt() / 2.0;
        seen[at].low = seen[at].low.min(t.a[2]).min(t.b[2]).min(t.c[2]);
    }
    let kind = Kind::of(file, reference);
    let low = file.to_ascii_lowercase();
    let led = low.starts_with("led") || low.contains("_led") || low.contains("-led") || reference.to_ascii_uppercase().starts_with("LED");
    let whole: f32 = seen.iter().map(|s| s.area).sum();
    let bottom = seen.iter().map(|s| s.low).fold(f32::MAX, f32::min);
    // whether the model draws its leads in a metal of its own
    let leads = |but: u32| seen.iter().any(|s| s.color != but && s.low <= bottom + 0.05 && metal(chan(s.color)).is_some());
    seen.iter().map(|s| {
        let c = chan(s.color);
        let stuff = match library(c) {
            _ if s.color >> 24 != 0 => if led { Stuff::Lens } else { Stuff::Glass },
            // the library paints a sleeve, a dipped disc and a housing alike
            Some(Stuff::Plastic) => body(kind, led, c),
            // and a trimmer's housing in its blue glass
            Some(Stuff::Glass) if !matches!(kind, Kind::Chip | Kind::Tube) => body(kind, led, c),
            Some(Stuff::Mould) if kind == Kind::Plastic => Stuff::Plastic,
            Some(Stuff::Mould) if kind == Kind::Electrolytic => Stuff::Sleeve,
            Some(Stuff::Mould) if kind == Kind::Magnetic => Stuff::Ferrite,
            Some(x) => x,
            None => match metal(c) {
                // most of a housing in the grey of a metal, over leads of another, is a grey housing
                Some(m) if !(s.area > whole * 0.5 && leads(s.color) && !matches!(kind, Kind::Crystal | Kind::Power | Kind::Electrolytic)) => if m == Stuff::Tin && kind == Kind::Electrolytic { Stuff::Aluminium } else { m },
                _ => body(kind, led, c),
            },
        };
        (s.color, stuff)
    }).collect()
}
/// `of`, as the wire has it.
pub fn bytes(looks: &[(u32, Stuff)]) -> Vec<u8> { looks.iter().flat_map(|(c, s)| { let (c, l) = (c.to_le_bytes(), s.bits().to_le_bytes()); [c[0], c[1], c[2], c[3], l[0], l[1]] }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    fn wire(c: [f32; 3]) -> u32 { c.iter().fold(0, |o, v| o << 8 | (linear(*v) * 255.0).round() as u32) }
    /// a square face of `side` mm at height `z`
    fn face(c: [f32; 3], side: f32, z: f32) -> Tri3 { Tri3 { a: [0.0, 0.0, z], b: [side, 0.0, z], c: [0.0, side, z], color: wire(c) } }
    const PIN: [f32; 3] = [0.824, 0.820, 0.781];
    fn made(body: [f32; 3], file: &str, reference: &str) -> Vec<Stuff> { of(&[face(PIN, 1.0, -3.0), face(body, 9.0, 0.5)], file, reference).into_iter().map(|x| x.1).collect() }

    #[test] fn looks_a_paint_is_no_metal_and_a_lead_is() {
        let yellow = [0.832, 0.680, 0.066];
        assert_eq!(made(yellow, "C_Axial_L12.0mm_D6.5mm_P20.00mm_Horizontal", "C3"), [Stuff::Tin, Stuff::Dipped], "a film capacitor is not gold");
        assert_eq!(made(yellow, "Terminal_1x02", "J1"), [Stuff::Tin, Stuff::Plastic]);
        assert_eq!(made([0.809, 0.426, 0.148], "C_Disc_D5.1mm_W3.2mm_P5.00mm", "C1")[1], Stuff::Dipped, "nor a disc copper");
        assert!(made([0.859, 0.738, 0.496], "PinHeader_1x02", "J2")[1].metal());
    }
    #[test] fn looks_the_same_paint_is_what_its_part_is() {
        let (blue, red, black) = ([0.137, 0.402, 0.727], [0.700, 0.100, 0.050], [0.148, 0.145, 0.145]);
        assert_eq!(made(blue, "CP_Radial_D10.0mm_P5.00mm", "C2")[1], Stuff::Sleeve);
        assert_eq!(made(red, "LED_D5.0mm", "D4")[1], Stuff::Lens);
        assert_eq!(made(red, "Relay_SPDT", "K1")[1], Stuff::Plastic);
        let glass = [0.0, 0.631244, 0.748016];
        assert_eq!((made(glass, "D_DO-35_SOD27", "D1")[1], made(glass, "Potentiometer_ACP", "RV1")[1]), (Stuff::Glass, Stuff::Plastic));
        assert_eq!(made([0.895, 0.891, 0.813], "R_0603_1608Metric", "R1")[1], Stuff::Ceramic);
        assert_eq!(made(black, "DIP-14_W7.62mm", "U1")[1], Stuff::Mould);
        assert_eq!(made(black, "Altech_AK300_1x02", "J1")[1], Stuff::Plastic);
    }
    #[test] fn looks_a_makers_own_colours_go_by_the_kind() {
        let grey = [0.75, 0.75, 0.75];
        assert_eq!(made(grey, "housing", "J7")[1], Stuff::Plastic, "a grey housing over tinned leads");
        assert_eq!(made(grey, "Crystal_HC49", "Y1")[1], Stuff::Tin, "a crystal's can");
        assert_eq!(made([0.12, 0.12, 0.12], "part", "L2")[1], Stuff::Ferrite);
        assert_eq!(made([0.05, 0.3, 0.6], "part", "C9")[1], Stuff::Dipped);
    }
    #[test] fn looks_the_wire_is_six_bytes_a_colour_and_never_unsaid() {
        for s in [Stuff::Tin, Stuff::Steel, Stuff::Gold, Stuff::Copper, Stuff::Aluminium, Stuff::Mould, Stuff::Plastic, Stuff::Sleeve, Stuff::Dipped, Stuff::Ceramic, Stuff::Ferrite, Stuff::Glass, Stuff::Lens, Stuff::Ink, Stuff::Mask] { assert!(s.bits() >> 11 > 0, "{s:?}"); }
        assert_eq!(bytes(&[(0x01020304, Stuff::Tin)]), [4, 3, 2, 1, 0, 0x4f]);
    }
}
