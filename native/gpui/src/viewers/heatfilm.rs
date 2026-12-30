//! How the board warms over simulated time (`mgmt.power.film`, the hub's kicad/thermal.rs `film`), drawn on the 3D page: what to colour at an
//! instant (`Heat`, taken by solid_gpu.rs and raster.rs alike) and the bar's own rules. The hub decides the instants, the colours, the numbers on
//! the scale and what happens. The web draws the same (heat-film.ts, solid3d.ts).
use crate::i18n::tf;
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

/// A circuit at work (`mgmt.power.run`, the hub's kicad/cases_run.rs) in place of how it warms: only SexyRendr paints it, on the board's own copper.
pub struct Run { /** by volts, else by current */ pub volts: bool, /** the legend's numbers and their places on it */ pub ticks: Vec<(f64, f32)>, /** the nets that move, the most first: their volts at each instant */ pub nets: Vec<(String, Vec<f64>)>, /** the most amps through a part */ pub parts: HashMap<String, Vec<f64>>, pub lights: HashMap<String, Vec<f64>>, /** a lamp whose full current nobody gave */ pub guessed: bool, /** the parts nobody simulated */ pub still: Vec<String> }
pub struct Film {
    pub run: Option<Run>,
    /** the hub's own answer, for SexyRendr to read (studio.rs) */ pub raw: Arc<str>, /** the simulated case it is of, else empty */ pub case: String,
    /** the watts are the mean of so many seconds of the circuit at work, s */ pub mean_of: Option<f64>, pub ambient: f64, pub high: f64, pub ticks: Vec<f64>, /** sRGB, 0 to 1 */ pub colors: Arc<Vec<[f32; 3]>>, pub at: Vec<f64>, pub hottest: Vec<f64>, /** what the hub does not know the size of */ pub no_mass: Vec<String>,
    corner: [f32; 2], pitch: f32, size: (usize, usize), scale: f32, cells: Vec<u16>, parts: HashMap<String, Vec<f64>>, /** each part's layers from the board up at each instant, °C, and how high it stands (under 0: on the back) */ bodies: HashMap<String, (f32, Vec<[f64; 6]>)>, events: Vec<Event>,
}
struct Event { at: f64, kind: String, part: String, limit: f64, /** the part's kind */ of: String, /** the limit is its kind's, not its own */ typical: bool }
/// A part at an instant: the height of its foot, how far it stands up from there (mm, down on the back), and its layers' rises over the air from the
/// board up, K (under 0: not known).
pub type Row = [f32; 8];
/// A part's rise at the height `z`, evenly from layer to layer (solid.wgsl `layered`).
pub fn layered(r: &Row, z: f32) -> f32 {
    let q = (((z - r[0]) / r[1]).clamp(0.0, 1.0) * 6.0 - 0.5).clamp(0.0, 5.0);
    let k = (q as usize).min(4);
    r[2 + k] + (r[3 + k] - r[2 + k]) * (q - k as f32)
}
/// What may happen to a part past its limit, by its kind (kicad/thermal_parts.rs `Kind`).
pub fn risk_of(kind: &str) -> String {
    match kind {
        "electrolytic" => tf("gpui.mgmt.thermal.risk.electrolytic", &[]), "tantalum" => tf("gpui.mgmt.thermal.risk.tantalum", &[]), "ceramic" => tf("gpui.mgmt.thermal.risk.ceramic", &[]),
        "resistor" => tf("gpui.mgmt.thermal.risk.resistor", &[]), "plastic" => tf("gpui.mgmt.thermal.risk.plastic", &[]), "chip" | "power" => tf("gpui.mgmt.thermal.risk.chip", &[]), _ => String::new(),
    }
}
/// Smoke over the parts past a limit (raystudio_moving.wgsl `smoked`): where each plume begins and how wide it is there, and how long it has burned with
/// the film's clock. A sign that says which part and from when; a part over its limit need not smoke, and the film's bar says so. The web's smoke.ts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Smoke { pub at: [[f32; 4]; 6], pub burned: [[f32; 4]; 6] }
/// The board's colours at an instant: each face's rise over the air (K) by its cells, and each part's.
#[derive(Clone, Debug, PartialEq)]
pub struct Heat { pub size: (usize, usize), /** left and top, mm, y down */ pub corner: [f32; 2], pub pitch: f32, /** the height between the two faces, mm */ pub mid: f32, /** the scale's length, K */ pub span: f32, pub shades: Arc<Vec<[f32; 3]>>, /** the front's, then the back's */ pub faces: Vec<f32>, parts: HashMap<String, Row>, /** over the parts past a limit */ pub smoke: Option<Smoke> }

/// How long the whole film plays, s, and how many times faster it can go.
pub const PLAYS: f32 = 14.0;
pub const SPEEDS: [f32; 4] = [0.5, 1.0, 2.0, 4.0];
/// How far the board has turned to a side by `way` while the film plays, radians.
pub fn turned(way: f32) -> f32 { 0.28 * (way * std::f32::consts::TAU).sin() }
/// The two instants `s` is between, and how far it is from the first to the second.
pub fn between(at: &[f64], s: f64) -> (usize, usize, f64) {
    if at.len() < 2 { return (0, 0, 0.0) }
    let i = at.iter().rposition(|t| *t <= s).unwrap_or(0).min(at.len() - 2);
    (i, i + 1, ((s - at[i]) / (at[i + 1] - at[i])).clamp(0.0, 1.0))
}
fn value_at(at: &[f64], v: &[f64], s: f64) -> f64 { let (i, j, f) = between(at, s); match (v.get(i), v.get(j)) { (Some(a), Some(b)) => a + (b - a) * f, _ => 0.0 } }
/// A circuit's own time: thousandths where they count.
pub fn instant(s: f64, all: f64) -> String { if all < 0.1 { format!("{:.2} ms", s * 1e3) } else if all < 10.0 { format!("{s:.2} s") } else { clock(s) } } // i18n-ok: units
pub fn clock(s: f64) -> String { if s < 59.5 { format!("{s:.0} s") } else { let s = s.round() as u64; format!("{} min {:02} s", s / 60, s % 60) } } // i18n-ok: units

impl Film {
    pub fn read(v: &Value) -> Option<Film> {
        use base64::Engine;
        let nums = |v: &Value| -> Vec<f64> { v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect() };
        let num = |k: &str| v[k].as_f64().map(|n| n as f32);
        let at = nums(&v["at"]);
        if v["copper"] == true { return Film::at_work(v, at) }
        let size = (v["nx"].as_u64()? as usize, v["ny"].as_u64()? as usize);
        let bytes = base64::engine::general_purpose::STANDARD.decode(v["faces"].as_str()?).ok()?;
        let cells: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let colors: Vec<[f32; 3]> = v["colors"].as_array()?.iter().filter_map(|c| u32::from_str_radix(c.as_str()?.trim_start_matches('#'), 16).ok()).map(|c| [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)).collect();
        let hottest = nums(&v["hottest"]);
        let whole = !at.is_empty() && colors.len() > 1 && hottest.len() == at.len() && size.0 * size.1 > 0 && cells.len() == size.0.checked_mul(size.1)?.checked_mul(at.len() * 2)?;
        if !whole { return None }
        let parts = v["parts"].as_object()?.iter().map(|(k, v)| (k.clone(), nums(v))).collect();
        let bodies = v["bodies"].as_object().into_iter().flatten().filter_map(|(k, b)| {
            let t: Vec<[f64; 6]> = b["t"].as_array()?.iter().filter_map(|r| nums(r).try_into().ok()).collect();
            let high = (b["high"].as_f64()? as f32).max(0.01);
            (t.len() == at.len()).then(|| (k.clone(), (if b["back"] == true { -high } else { high }, t)))
        }).collect();
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let events = v["events"].as_array().into_iter().flatten().filter_map(|e| Some(Event { at: e["at"].as_f64()?, kind: text(&e["kind"]), part: text(&e["ref"]), limit: e["limit_c"].as_f64().unwrap_or(0.0), of: text(&e["of"]), typical: e["typical"] == true })).collect();
        Some(Film { run: None, mean_of: v["mean_of"].as_f64(), raw: v.to_string().into(), case: v["case"].as_str().unwrap_or("").into(), ambient: v["ambient_c"].as_f64()?, high: v["high"].as_f64()?, ticks: nums(&v["ticks"]), colors: Arc::new(colors), at, hottest, no_mass: v["no_mass"].as_array().into_iter().flatten().map(text).collect(),
            corner: [num("x0")?, num("y0")?], pitch: num("pitch")?, size, scale: num("scale")?, cells, parts, bodies, events })
    }
    fn at_work(v: &Value, at: Vec<f64>) -> Option<Film> {
        let nums = |v: &Value| -> Vec<f64> { v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect() };
        let each = |v: &Value| -> HashMap<String, Vec<f64>> { v.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), nums(v))).filter(|x| x.1.len() == at.len()).collect() };
        let colors: Vec<[f32; 3]> = v["colors"]["dark"].as_array()?.iter().filter_map(|c| u32::from_str_radix(c.as_str()?.trim_start_matches('#'), 16).ok()).map(|c| [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)).collect();
        if at.len() < 2 || colors.len() < 2 || v["frames"].as_array()?.len() != at.len() { return None }
        let span = |s: &[f64]| s.iter().copied().fold(f64::MIN, f64::max) - s.iter().copied().fold(f64::MAX, f64::min);
        let mut nets: Vec<(String, Vec<f64>)> = each(&v["nets"]).into_iter().filter(|n| span(&n.1) > 1e-3).collect();
        nets.sort_by(|a, b| span(&b.1).total_cmp(&span(&a.1)).then_with(|| a.0.cmp(&b.0)));
        let run = Run { volts: v["kind"] == "voltage", ticks: v["ticks"].as_array().into_iter().flatten().filter_map(|t| Some((t[0].as_f64()?, t[1].as_f64()? as f32))).collect(), nets, parts: each(&v["parts"]), lights: each(&v["lights"]),
            guessed: v["lamps"].as_array().into_iter().flatten().any(|l| l["source"].is_null()), still: v["still"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(String::from)).collect() };
        Some(Film { run: Some(run), mean_of: None, raw: v.to_string().into(), case: v["case"].as_str().unwrap_or("").into(), ambient: 0.0, high: 1.0, ticks: vec![], colors: Arc::new(colors), hottest: vec![0.0; at.len()], at, no_mass: vec![],
            corner: [0.0; 2], pitch: 1.0, size: (1, 1), scale: 1.0, cells: vec![], parts: HashMap::new(), bodies: HashMap::new(), events: vec![] })
    }
    /// How long it plays, s: what a circuit does goes at its own pace where an eye can follow it.
    pub fn plays(&self) -> f32 { match &self.run { Some(_) => (self.at.last().copied().unwrap_or(0.0) as f32).clamp(5.0, 30.0), None => PLAYS } }
    /// How many times slower than it is that shows it, 1 for its own pace.
    pub fn slowed(&self) -> f64 { self.plays() as f64 / self.at.last().copied().unwrap_or(1.0).max(1e-12) }
    /// The value of one of its signals at `s`.
    pub fn of(&self, v: &[f64], s: f64) -> f64 { value_at(&self.at, v, s) }
    /// What a part comes to, °C, and whether it was still warming when the solder melted and the film ended.
    pub fn settled(&self, r: &str) -> Option<(f64, bool)> { Some((self.parts.get(r)?.last().copied()?, self.events.iter().any(|e| e.kind == "melts"))) }
    /// Most happens at first, so the bar's way (0 to 1) is the root of the time; a circuit's goes on evenly.
    pub fn seconds(&self, way: f32) -> f64 { if self.run.is_some() { return way as f64 * self.at.last().copied().unwrap_or(0.0) } (way as f64).powi(2) * self.at.last().copied().unwrap_or(0.0) }
    pub fn hottest_at(&self, s: f64) -> f64 { value_at(&self.at, &self.hottest, s) }
    /// `mid`: the height between the board's faces, and `half` how far each is from it, mm.
    pub fn heat(&self, s: f64, mid: f32, half: f32) -> Heat {
        // what runs in the copper is not this view's to paint: the board as it is
        if self.run.is_some() { return Heat { size: (1, 1), corner: self.corner, pitch: 1.0, mid, span: 1.0, shades: self.colors.clone(), faces: vec![0.0; 2], parts: HashMap::new(), smoke: None } }
        let ((i, j, f), n) = (between(&self.at, s), self.size.0 * self.size.1 * 2);
        let (a, b) = (&self.cells[i * n..][..n], &self.cells[j * n..][..n]);
        Heat { size: self.size, corner: self.corner, pitch: self.pitch, mid, span: (self.high - self.ambient).max(0.1) as f32, shades: self.colors.clone(),
            faces: a.iter().zip(b).map(|(a, b)| (*a as f32 + (*b as f32 - *a as f32) * f as f32) * self.scale).collect(),
            parts: self.parts.iter().map(|(k, v)| {
                let mut row: Row = [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                match self.bodies.get(k) {
                    Some((high, t)) => { (row[0], row[1]) = (mid + half * high.signum(), *high); for c in 0..6 { row[2 + c] = (t[i][c] + (t[j][c] - t[i][c]) * f - self.ambient) as f32 } }
                    None => row[2..].fill((value_at(&self.at, v, s) - self.ambient) as f32),
                }
                (k.clone(), row)
            }).collect(), smoke: None }
    }
    /// Whether a part passes a limit in it.
    pub fn over(&self) -> bool { self.events.iter().any(|e| e.kind == "limit") }
    /// The film's own clock, s of its playing: most of the simulated time is late, so it goes with the root of it. It stands still with the bar.
    fn played(&self, s: f64) -> f32 { PLAYS * (s.max(0.0) / self.at.last().copied().unwrap_or(1.0).max(1e-6)).sqrt() as f32 }
    /// The smoke at `s`: over the parts past a limit by then, first the first, that stand on the side that is seen (`side`: 1 over, -1 under). `at`: a part's box.
    pub fn smoke(&self, s: f64, side: f32, mid: f32, at: impl Fn(&str) -> Option<([f32; 3], [f32; 3])>) -> Option<Smoke> {
        let (mut out, mut n, clock) = (Smoke::default(), 0, self.played(s)); let mut seen: Vec<&str> = vec![];
        for e in self.events.iter().filter(|e| e.kind == "limit" && e.at <= s) {
            if n == out.at.len() || seen.contains(&e.part.as_str()) { continue }
            seen.push(&e.part);
            let (Some((low, high)), age) = (at(&e.part), clock - self.played(e.at)) else { continue };
            // (the box alone would take a part with long pins for one on the other side)
            let back = self.bodies.get(&e.part).map_or(high[2] - mid < mid - low[2], |b| b.0 < 0.0);
            if age <= 0.0 || back == (side > 0.0) { continue }
            out.at[n] = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, if side > 0.0 { high[2] } else { low[2] }, ((high[0] - low[0]).min(high[1] - low[1]) * 0.4).clamp(0.5, 5.0)];
            out.burned[n] = [age, clock, 0.0, 0.0]; n += 1;
        }
        (n > 0).then_some(out)
    }
    /// What has happened by `s`, the last of it; before anything has, nothing.
    pub fn saying(&self, s: f64) -> String {
        let Some(e) = self.events.iter().rfind(|e| e.at <= s) else { return String::new() };
        if e.kind == "melts" { let c = ("c", format!("{:.0}", e.limit).into()); return if e.part.is_empty() { tf("gpui.mgmt.thermal.film.melts.board", &[c]) } else { tf("gpui.mgmt.thermal.film.melts", &[("ref", e.part.clone().into()), c]) } }
        if e.kind != "limit" { return tf("gpui.mgmt.thermal.film.warms", &[("ref", e.part.clone().into())]) }
        let of = [("ref", e.part.clone().into()), ("c", format!("{:.0}", e.limit).into())];
        let over = if e.typical { tf("gpui.mgmt.thermal.film.typical", &of) } else { tf("gpui.mgmt.thermal.film.limit", &of) };
        format!("{over} {}", risk_of(&e.of)).trim().to_string() // i18n-ok: two sentences of the catalog
    }
}
fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn srgb(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 } }
fn linear(x: f32) -> f32 { if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } }
impl Heat {
    /// A part by its reference.
    pub fn part(&self, r: &str) -> Row { self.parts.get(r).copied().unwrap_or([0.0, 1.0, -1.0, -1.0, -1.0, -1.0, -1.0, -1.0]) }
    /// The rise of the board at a point of the model (mm, y up), evenly from cell to cell.
    pub fn board(&self, p: [f32; 3]) -> f32 {
        let (nx, ny) = self.size;
        let u = ((p[0] - self.corner[0]) / self.pitch - 0.5).clamp(0.0, (nx - 1) as f32);
        let v = ((-p[1] - self.corner[1]) / self.pitch - 0.5).clamp(0.0, (ny - 1) as f32);
        let (i, j) = (u as usize, v as usize);
        let (i1, j1, s, t) = ((i + 1).min(nx - 1), (j + 1).min(ny - 1), u - i as f32, v - j as f32);
        let f = &self.faces[if p[2] > self.mid { 0 } else { nx * ny }..];
        (f[j * nx + i] * (1.0 - s) + f[j * nx + i1] * s) * (1.0 - t) + (f[j1 * nx + i] * (1.0 - s) + f[j1 * nx + i1] * s) * t
    }
    /// A lit colour (linear light) with the heat's over it. `light`: how much the lamps fall on the point. What is hot shines, what has not
    /// warmed looks as it is, and a surface's own marks and gloss show through.
    pub fn over(&self, rgb: [f32; 3], rise: f32, light: f32) -> [f32; 3] {
        let way = (rise / self.span).clamp(0.0, 1.0);
        let q = way * (self.shades.len() - 1) as f32;
        let k = (q as usize).min(self.shades.len() - 2);
        let was: [f32; 3] = std::array::from_fn(|c| srgb(rgb[c]));
        let shine = { let s = smoothstep(0.55, 1.0, way) * 0.7; ((0.35 + 0.72 * light) * (1.0 - s) + s) * (0.9 + 0.3 * (0.3 * was[0] + 0.59 * was[1] + 0.11 * was[2])) };
        let much = smoothstep(0.6, 9.0, rise) * 0.93;
        std::array::from_fn(|c| {
            let hot = (self.shades[k][c] + (self.shades[k + 1][c] - self.shades[k][c]) * (q - k as f32)) * shine;
            linear((was[c] + (hot - was[c]) * much).clamp(0.0, 1.0))
        })
    }
    /// What the shader reads (solid.wgsl `heat`): the head, the shades, the faces, where each group's parts begin, and the parts.
    /// `parts`: each fade group's instances (Layers::rows).
    pub fn pack(&self, parts: &[Vec<Row>]) -> Vec<f32> {
        let mut v = vec![self.size.0 as f32, self.size.1 as f32, self.corner[0], self.corner[1], self.pitch, self.mid, self.span, self.shades.len() as f32];
        v.extend(self.shades.iter().flatten());
        v.extend(&self.faces);
        let mut at = v.len() + parts.len();
        for p in parts { v.push(at as f32); at += p.len() * 8; }
        v.extend(parts.iter().flatten().flatten());
        v
    }
}
/// A shade as the window paints it.
pub fn shade(c: [f32; 3]) -> gpui::Rgba { gpui::Rgba { r: c[0], g: c[1], b: c[2], a: 1.0 } }

#[cfg(test)]
pub(crate) fn sample() -> Value {
    use base64::Engine;
    // two instants of a board of 2 x 1 cells, 10 mm each: the front's left cell warms by 50 K, its right one by 10, the back by 20
    let faces: Vec<u8> = [0u16, 0, 0, 0, 500, 100, 200, 200].iter().flat_map(|v| v.to_le_bytes()).collect();
    serde_json::json!({"ambient_c": 25.0, "high": 75.0, "ticks": [40, 60], "colors": ["#000000", "#ff0000", "#ffffff"], "at": [0.0, 100.0], "hottest": [25.0, 75.0], "no_mass": ["R9"],
        "x0": 0.0, "y0": 0.0, "pitch": 10.0, "nx": 2, "ny": 1, "scale": 0.1, "faces": base64::engine::general_purpose::STANDARD.encode(faces), "parts": {"U1": [25.0, 65.0]}, "bodies": {"U1": {"back": false, "high": 6.0, "t": [[25, 25, 25, 25, 25, 25], [75, 65, 55, 45, 35, 25]]}},
        "events": [{"at": 10.0, "kind": "warms", "ref": "U1"}, {"at": 50.0, "kind": "limit", "ref": "U1", "limit_c": 45.0, "of": "electrolytic", "typical": true}]})
}
#[cfg(test)]
mod tests {
    use super::{between, clock, layered, sample, Film};
    use serde_json::json;
    #[test] fn heatfilm_a_part_smokes_from_its_limit_on_on_the_side_it_stands_on() {
        let f = Film::read(&sample()).unwrap();
        // its pins go farther down than its body stands up
        let at = |r: &str| (r == "U1").then_some(([0.0, 0.0, -6.0], [4.0, 10.0, 4.0]));
        assert!(f.over() && f.smoke(49.0, 1.0, 0.0, at).is_none() && f.smoke(100.0, -1.0, 0.0, at).is_none() && f.smoke(100.0, 1.0, 0.0, |_| None).is_none());
        let s = f.smoke(100.0, 1.0, 0.0, at).unwrap();
        assert_eq!(s.at[0], [2.0, 5.0, 4.0, 1.6]); assert_eq!(s.burned[1][0], 0.0);
        assert!((s.burned[0][0] - super::PLAYS * (1.0 - 0.5f32.sqrt())).abs() < 1e-3 && s.burned[0][1] == super::PLAYS);
    }
    #[test] fn heatfilm_a_circuit_at_work_goes_at_its_own_pace() {
        let v = json!({"copper": true, "case": "Blinks", "kind": "voltage", "at": [0.0, 1.0, 8.0], "frames": ["", "", ""], "colors": {"dark": ["#000000", "#ffffff"]}, "ticks": [[0, 0], [5, 1]], "nets": {"GND": [0, 0, 0], "VCC": [5, 5, 5], "LED": [0, 2, 0], "OUT": [0, 5, 1]}, "parts": {"D1": [0.0, 0.01, 0.0]}, "lights": {"D1": [0, 0.5, 0]}, "lamps": [{"ref": "D1", "amps": 0.02}], "still": ["U1"]});
        let f = Film::read(&v).unwrap(); let r = f.run.as_ref().unwrap();
        assert_eq!(r.nets.iter().map(|n| n.0.as_str()).collect::<Vec<_>>(), ["OUT", "LED"], "what stands still is not said");
        assert_eq!((f.seconds(0.5), f.plays(), f.slowed(), f.of(&r.nets[0].1, 0.5)), (4.0, 8.0, 1.0, 2.5));
        assert!(r.volts && r.guessed && !f.over() && f.heat(4.0, 0.0, 0.8).board([1.0, 1.0, 1.0]) == 0.0);
        let mut quick = v.clone(); quick["at"] = json!([0.0, 0.001, 0.002]);
        assert_eq!((Film::read(&quick).unwrap().slowed().round(), super::instant(0.001, 0.002)), (2500.0, "1.00 ms".into()));
        let mut torn = v; torn["frames"] = json!([""]); assert!(Film::read(&torn).is_none());
    }
    #[test] fn heatfilm_goes_evenly_between_two_instants() {
        assert_eq!((between(&[0.0, 10.0, 30.0], 20.0), between(&[0.0, 10.0], 99.0), between(&[5.0], 1.0)), ((1, 2, 0.5), (0, 1, 1.0), (0, 0, 0.0)));
        let f = Film::read(&sample()).unwrap();
        let h = f.heat(50.0, 0.8, 0.8);
        assert_eq!((h.board([5.0, -5.0, 1.6]), h.board([10.0, -5.0, 1.6]), h.board([5.0, -5.0, 0.0])), (25.0, 15.0, 10.0));
        let at = |z: f32| layered(&h.part("U1"), z);
        assert_eq!((at(0.0), at(3.1), at(4.6), at(9.0), layered(&h.part("U2"), 2.0)), (25.0, 20.0, 12.5, 0.0, -1.0));
        assert_eq!((f.hottest_at(50.0), f.seconds(0.5)), (50.0, 25.0));
    }
    #[test] fn heatfilm_leaves_what_is_cold_as_it_is_and_colours_what_is_hot() {
        let h = Film::read(&sample()).unwrap().heat(100.0, 0.8, 0.8);
        let (grey, cold, hot) = ([0.2f32; 3], h.over([0.2; 3], 0.5, 0.5), h.over([0.2; 3], 50.0, 0.5));
        assert!((0..3).all(|i| (cold[i] - grey[i]).abs() < 1e-4) && hot.iter().all(|v| *v > 0.8), "{cold:?} {hot:?}");
    }
    #[test] fn heatfilm_says_what_happened_last_and_reads_only_a_whole_film() {
        let f = Film::read(&sample()).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&f.raw).unwrap(), sample(), "what SexyRendr is given");
        assert!(f.saying(5.0).is_empty() && f.saying(20.0).contains("U1") && f.saying(60.0).contains("45"));
        assert_eq!((clock(12.4), clock(59.7), clock(182.0)), ("12 s".into(), "1 min 00 s".into(), "3 min 02 s".to_string()));
        for (k, bad) in [("faces", json!("AAAA")), ("colors", json!([])), ("hottest", json!([1.0]))] { let mut v = sample(); v[k] = bad; assert!(Film::read(&v).is_none(), "{k}"); }
    }
}
