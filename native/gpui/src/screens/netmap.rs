//! A net's map over the board: its copper coloured by the volts lost in it or by its current density (the hub's kicad/copper_map.rs), or the whole
//! board by its estimated temperature (kicad/thermal.rs), asked for with `mgmt.power.map` from the Power panel. The hub decides the steps, the colours and the shapes; here they are painted over the dimmed plot, with the
//! source, the loads and the peak marked, and a legend. Paint only: the camera and what is lit stay as they are. The web draws the same (net-map.ts).
use super::{mgmt_power::{three, unit}, plot::View, plotview::{outline, TessKey}};
use crate::{hub::Command, i18n::tf, screens::settings::Secret, viewers::layers::{plan, Masks}, Backplane};
use gpui::{prelude::*, *};
use serde_json::{json, Value};
use std::{rc::Rc, time::{Duration, Instant}};

pub struct Layer { pub layer: u32, pub steps: Vec<(usize, Vec<Vec<f32>>)> }
/// What a mark is: the net's source, a load with its volts lost and amps, the densest current or the hottest point, or a part and the °C under it.
#[derive(Debug, PartialEq)]
pub enum What { Source(String), Load(String, f64, f64), Peak(f64), Part(String, f64) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Voltage, Current, /** of the whole board: its net is empty */ Temperature }
pub struct Mark { pub at: (f32, f32), pub what: What }
pub struct Map { pub net: String, pub kind: Kind, /** how solid the paint is: less than 1 for a map that covers the board */ pub opacity: f32, pub air: f64, pub steps: Vec<f64>, pub peak: f64, dark: Vec<u32>, light: Vec<u32>, /** back to front */ pub layers: Vec<Layer>, pub marks: Vec<Mark> }

impl Map {
    pub fn read(v: &Value) -> Option<Map> {
        let colours = |k: &str| -> Vec<u32> { v["colors"][k].as_array().into_iter().flatten().filter_map(|c| u32::from_str_radix(c.as_str()?.trim_start_matches('#'), 16).ok()).collect() };
        let nums = |r: &Value| -> Vec<f32> { r.as_array().into_iter().flatten().filter_map(|n| n.as_f64().map(|n| n as f32)).collect() };
        let layers = v["layers"].as_array()?.iter().rev().map(|l| Some(Layer { layer: l["layer"].as_u64()? as u32,
            steps: l["steps"].as_array()?.iter().map(|s| Some((s[0].as_u64()? as usize, s[1].as_array()?.iter().map(nums).collect()))).collect::<Option<_>>()? })).collect::<Option<_>>()?;
        let marks = v["marks"].as_array().into_iter().flatten().filter_map(|m| {
            let pad = || m["pad"].as_str().unwrap_or("").to_string();
            let what = if let Some(p) = m["peak"].as_f64() { What::Peak(p) } else if let Some(c) = m["celsius"].as_f64() { What::Part(pad(), c) } else if m["source"] == true { What::Source(pad()) } else { What::Load(pad(), m["volts"].as_f64()?, m["amps"].as_f64()?) };
            Some(Mark { at: (m["at"][0].as_f64()? as f32, m["at"][1].as_f64()? as f32), what })
        }).collect();
        let kind = match v["kind"].as_str()? { "voltage" => Kind::Voltage, "current" => Kind::Current, "temperature" => Kind::Temperature, _ => return None };
        let m = Map { net: v["net"].as_str()?.into(), kind, opacity: v["opacity"].as_f64().unwrap_or(1.0) as f32, air: v["ambient_c"].as_f64().unwrap_or(0.0), steps: v["steps"].as_array()?.iter().filter_map(Value::as_f64).collect(), peak: v["peak"].as_f64()?, dark: colours("dark"), light: colours("light"), layers, marks };
        (!m.steps.is_empty() && m.dark.len() == m.steps.len() && m.light.len() == m.steps.len()).then_some(m)
    }
    fn colours(&self, light: bool) -> &[u32] { if light { &self.light } else { &self.dark } }
    pub fn value(&self, v: f64) -> String { match self.kind { Kind::Voltage => unit(v, "V"), Kind::Current => format!("{} A/mm²", three(v)), Kind::Temperature => format!("{} °C", three(v)) } } // i18n-ok: a value with its unit
    pub fn mark(&self, m: &Mark) -> String {
        match &m.what {
            What::Source(pad) => pad.clone(),
            What::Load(pad, volts, amps) => format!("{pad} {}", if self.kind == Kind::Voltage { unit(*volts, "V") } else { unit(*amps, "A") }), // i18n-ok: a pad and a value with its unit
            What::Peak(p) if self.kind == Kind::Temperature => format!("≈ {p:.0} °C"),
            What::Peak(p) => self.value(*p),
            What::Part(name, c) => format!("{name} ≈ {c:.0} °C"),
        }
    }
    /// The legend's lines, the highest step first: its colour and what it begins at.
    pub fn legend(&self, light: bool) -> Vec<(u32, String)> {
        self.steps.iter().enumerate().rev().map(|(i, s)| (self.colours(light)[i], match (i, self.steps.get(1)) { (0, Some(next)) => format!("< {}", self.value(*next)), (0, None) => self.value(self.peak), _ => format!("≥ {}", self.value(*s)) })).collect()
    }
}

/// The map asked for in the Power panel, and what the hub answered. `of`: the panel's data it was asked with (other data is another board or other
/// currents, and the map is asked for again; the one on show stays until then).
#[derive(Default)]
pub struct State { pub want: Option<(String, String)>, of: Value, asked: Option<Instant>, map: Option<Rc<Map>> }

/// Whether a plot is the live board, which a map is of: not a schematic, Gerbers or a comparison.
pub fn fits(key: &str) -> bool { (key.starts_with("0|") || key.starts_with("5|")) && !key.contains("|diff\n") }
fn send(app: &mut Backplane) {
    let of = app.screens.mgmt.data("power");
    let project = app.screens.mgmt.project.clone();
    let st = &mut app.screens.mgmt.power_map;
    let Some((net, kind)) = st.want.clone() else { return };
    st.of = of; st.asked = Some(Instant::now());
    let _ = app.tx.try_send(Command::Rpc("mgmt.power.map".into(), Secret(json!({"project": project, "net": net, "kind": kind})), "power-map"));
}
/// A press on Voltage or Current: that map, or none when it is the one on.
pub fn toggle(app: &mut Backplane, net: &str, kind: &str) {
    let want = Some((net.to_string(), kind.to_string()));
    if app.screens.mgmt.power_map.want == want { app.screens.mgmt.power_map = State::default(); return }
    app.screens.mgmt.power_map.want = want;
    send(app);
}
/// While the panel is drawn: the map asked for again when the hub worked the nets out anew, gone when its net has no numbers any more.
pub fn follow(app: &mut Backplane, d: &Value) {
    let st = &app.screens.mgmt.power_map;
    let Some((net, kind)) = &st.want else { return };
    if st.of == *d { return }
    let has = if kind == "temperature" { d["thermal"]["status"] == "estimated" } else { d["rows"].as_array().into_iter().flatten().any(|r| r["net"] == net.as_str() && r["status"] == "computed") };
    if has { send(app) } else { app.screens.mgmt.power_map = State::default() }
}
/// The hub's answer: for what is asked for now, else let go.
pub fn got(app: &mut Backplane, v: &Value) {
    let took = app.screens.mgmt.power_map.asked.map_or(Duration::ZERO, |t| t.elapsed()).as_millis() as u64;
    let (r, project) = (&v["result"], app.screens.mgmt.project.clone());
    eprintln!("GPUI_LOG {}", json!({"event": "power_map", "ok": v["ok"], "net": r["net"], "kind": r["kind"], "ms": took, "error": v["error"]}));
    let st = &mut app.screens.mgmt.power_map;
    let Some((net, kind)) = &st.want else { return };
    if v["ok"] == true {
        if r["net"] == net.as_str() && r["kind"] == kind.as_str() && r["project"] == project.as_str() { st.map = Map::read(r).map(Rc::new); }
        return
    }
    *st = State::default();
    app.screens.mgmt.error = crate::hub::rpc_error(v);
}
/// The map to paint on this plot: only while the Power panel is the one open beside it.
pub fn shown(m: &super::mgmt::Mgmt, key: &str) -> Option<Rc<Map>> { if fits(key) && m.peek()["open"] == "power" { m.power_map.map.clone() } else { None } }

/// The map tessellated for one zoom and canvas, each step of each layer a path; a camera that only moved paints the same ones moved.
pub struct Tess { of: Rc<Map>, key: TessKey, layers: Vec<Vec<(usize, Path<Pixels>)>> }
impl Tess {
    fn make(map: &Rc<Map>, mut key: TessKey, v: &View, o: Point<Pixels>, w: f32, h: f32) -> Tess {
        key.whole(); // nothing is culled: these paths serve wherever the camera goes
        let mut pts = vec![];
        let layers = map.layers.iter().map(|l| l.steps.iter().filter_map(|(step, rings)| {
            let mut pb = PathBuilder::fill().with_style(PathStyle::Fill(FillOptions::non_zero()));
            let mut any = false;
            for r in rings {
                outline(r, v, w, h, &mut pts);
                if pts.len() < 3 { continue }
                for (i, p) in pts.iter().enumerate() { let q = point(o.x + px(p.0), o.y + px(p.1)); if i == 0 { pb.move_to(q) } else { pb.line_to(q) } }
                pb.close(); any = true;
            }
            if any { pb.build().ok().map(|p| (*step, p)) } else { None }
        }).collect()).collect();
        Tess { of: map.clone(), key, layers }
    }
}
/// Paints the map over the plot dimmed by `dim`. `kept` is the canvas's last tessellation of one.
#[allow(clippy::too_many_arguments)]
pub fn paint(window: &mut Window, cx: &mut App, map: &Rc<Map>, kept: Option<Tess>, masks: &Masks, v: &View, b: Bounds<Pixels>, dim: Hsla, light: bool, net_color: bool) -> Tess {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let key = TessKey::of(&[], v, b, 0.0);
    let (tess, moved) = match kept.filter(|t| Rc::ptr_eq(&t.of, map)).and_then(|t| { let d = t.key.shifted(&key)?; Some((t, d)) }) {
        Some(t) => t,
        None => (Tess::make(map, key, v, b.origin, w, h), (0.0, 0.0)),
    };
    window.paint_quad(fill(b, dim));
    let moved = point(px(moved.0), px(moved.1));
    let order = plan(&map.layers.iter().map(|l| l.layer).collect::<Vec<_>>(), masks);
    // a map that lets the board through is painted of the topmost layer alone, or two would mix into a colour of neither
    let from = if map.opacity < 1.0 { order.len().saturating_sub(1) } else { 0 };
    for (i, fade) in order.into_iter().skip(from) {
        for (step, path) in &tess.layers[i] { let mut c = rgb(map.colours(light)[(*step).min(map.steps.len() - 1)]); c.a = fade * map.opacity; window.paint_path_at(path, moved, c); }
    }
    marks(window, cx, map, v, b, light);
    legend(window, cx, map, b, light, net_color);
    tess
}
/// Where a name goes beside its ring: to the right, or the left near the edge, moved down past the names already there.
pub fn place(at: (f32, f32), size: (f32, f32), w: f32, taken: &mut Vec<[f32; 4]>) -> (f32, f32) {
    let x = if at.0 + 10. + size.0 > w { at.0 - 10. - size.0 } else { at.0 + 10. };
    let mut y = at.1 - size.1 / 2.;
    for t in taken.iter() { if x < t[2] && x + size.0 > t[0] && y < t[3] && y + size.1 > t[1] { y = t[3] + 2. } }
    taken.push([x, y, x + size.0, y + size.1]);
    (x, y)
}
fn marks(window: &mut Window, cx: &mut App, map: &Map, v: &View, b: Bounds<Pixels>, light: bool) {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let (ink, plate): (Hsla, Hsla) = if light { (rgb(0x1b1d21).into(), rgba(0xffffffe0).into()) } else { (rgb(0xeef1f5).into(), rgba(0x0c0e12dc).into()) };
    let mut taken = vec![];
    for m in &map.marks {
        let c = v.to_px(m.at.0, m.at.1, w, h);
        if c.0 < -20. || c.1 < -20. || c.0 > w + 20. || c.1 > h + 20. { continue }
        let disc = |r: f32| Bounds { origin: point(b.origin.x + px(c.0 - r), b.origin.y + px(c.1 - r)), size: gpui::size(px(2. * r), px(2. * r)) };
        window.paint_quad(fill(disc(6.), ink).corner_radii(px(6.)));
        if !matches!(m.what, What::Source(_)) { window.paint_quad(fill(disc(4.), plate.alpha(1.0)).corner_radii(px(4.))); }
        let (text, th) = (map.mark(m), crate::scale::tpx(16.));
        let tw = say(window, cx, text.clone(), false, ink, None, th) + 8.;
        let at = place(c, (tw, f32::from(th)), w, &mut taken);
        let o = point(b.origin.x + px(at.0), b.origin.y + px(at.1));
        window.paint_quad(fill(Bounds { origin: o, size: gpui::size(px(tw), th) }, plate));
        say(window, cx, text, false, ink, Some(point(o.x + px(4.), o.y)), th);
    }
}

/// One line of text on the canvas, `th` high with its left end at `at`, or only its width when there is no `at`.
fn say(window: &mut Window, cx: &mut App, text: String, bold: bool, ink: Hsla, at: Option<Point<Pixels>>, th: Pixels) -> f32 {
    let mut font = crate::art::mono_font();
    if bold { font.weight = FontWeight::BOLD }
    let run = TextRun { len: text.len(), font, color: ink, background_color: None, underline: None, strikethrough: None };
    let line = window.text_system().shape_line(SharedString::from(text), crate::scale::tpx(11.), &[run], None);
    if let Some(at) = at { let _ = line.paint(at, th, window, cx); }
    f32::from(line.width)
}
/// The legend at the board's corner: what the colours are of, the net, and where each begins. `up`: above another legend already there.
fn legend(window: &mut Window, cx: &mut App, map: &Map, b: Bounds<Pixels>, light: bool, up: bool) {
    let c = |n: &str| -> Hsla { crate::theme::color(light, n).into() };
    let (row, pad) = (crate::scale::tpx(15.), px(8.));
    let mut lines: Vec<(Option<u32>, String, Hsla)> = vec![(None, tf(match map.kind { Kind::Voltage => "gpui.mgmt.power.map.lost", Kind::Current => "gpui.mgmt.power.map.density", Kind::Temperature => "gpui.mgmt.power.map.temperature" }, &[]), c("text")),
        (None, if map.kind == Kind::Temperature { tf("gpui.mgmt.thermal.air", &[("c", three(map.air).into())]) } else { map.net.clone() }, c("dim"))];
    lines.extend(map.legend(light).into_iter().map(|(col, text)| (Some(col), text, c("text"))));
    let wide = lines.iter().enumerate().map(|(i, (col, t, ink))| say(window, cx, t.clone(), i == 0, *ink, None, row) + if col.is_some() { 22. } else { 0. }).fold(0., f32::max);
    let (w, h) = (px(wide) + pad * 2., row * lines.len() as f32 + px(4.) + pad);
    let o = point(b.right() - px(8.) - w, b.bottom() - px(if up { 56. } else { 8. }) - h);
    window.paint_quad(quad(Bounds { origin: o, size: gpui::size(w, h) }, px(0.), c("panel"), px(1.), c("rule"), BorderStyle::Solid));
    let mut y = o.y + pad / 2.;
    for (i, (col, text, ink)) in lines.into_iter().enumerate() {
        if i == 2 { y += px(4.) }
        let mut x = o.x + pad;
        if let Some(col) = col { window.paint_quad(fill(Bounds { origin: point(x, y), size: gpui::size(px(14.), row) }, { let mut c = rgb(col); c.a = map.opacity; c })); x += px(22.); }
        say(window, cx, text, i == 0, ink, Some(point(x, y)), row);
        y += row;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    fn answer(kind: &str) -> Value {
        json!({"net": "P", "kind": kind, "steps": [0.0, 0.01, 0.02], "colors": {"dark": ["#000001", "#000002", "#000003"], "light": ["#000004", "#000005", "#000006"]}, "peak": 0.025,
            "layers": [{"layer": 12, "name": "F.Cu", "steps": [[0, [[0, 0, 1000, 0, 1000, 1000]]], [2, [[0, 0, 500, 0, 500, 500]]]]}, {"layer": 5, "name": "B.Cu", "steps": []}],
            "marks": [{"at": [0, 0], "pad": "J1.1", "source": true, "amps": null, "volts": 0.0}, {"at": [1000, 0], "pad": "U1.4", "source": false, "amps": 0.25, "volts": 0.025}]})
    }
    #[test] fn netmap_reads_the_hubs_answer_back_to_front() {
        let m = Map::read(&answer("voltage")).unwrap();
        assert_eq!(m.layers.iter().map(|l| l.layer).collect::<Vec<_>>(), [5, 12]);
        assert_eq!(m.layers[1].steps[1], (2, vec![vec![0., 0., 500., 0., 500., 500.]]));
        assert_eq!(m.marks.iter().map(|k| m.mark(k)).collect::<Vec<_>>(), ["J1.1", "U1.4 25 mV"]);
        assert_eq!(m.legend(false), [(3, "≥ 20 mV".to_string()), (2, "≥ 10 mV".into()), (1, "< 10 mV".into())]);
        let c = Map::read(&answer("current")).unwrap();
        assert_eq!((c.mark(&c.marks[1]), c.legend(true)[0].clone()), ("U1.4 250 mA".into(), (6, "≥ 0.02 A/mm²".into())));
        let mut short = answer("voltage"); short["colors"]["dark"] = json!(["#000001"]); assert!(Map::read(&short).is_none(), "a colour for each step");
    }
    #[test] fn netmap_of_the_temperature_names_the_parts_and_lets_the_board_through() {
        let mut v = answer("temperature");
        for (k, x) in [("net", json!("")), ("steps", json!([40.0, 45.0, 50.0])), ("opacity", json!(0.72)), ("ambient_c", json!(30.0)), ("peak", json!(53.4)),
            ("marks", json!([{"at": [0, 0], "pad": "U1", "celsius": 51.6}, {"at": [9, 9], "peak": 53.4, "layer": 12}]))] { v[k] = x }
        let m = Map::read(&v).unwrap();
        assert_eq!((m.kind, m.opacity, m.air), (Kind::Temperature, 0.72, 30.0));
        assert_eq!(m.marks.iter().map(|k| m.mark(k)).collect::<Vec<_>>(), ["U1 ≈ 52 °C", "≈ 53 °C"]);
        assert_eq!(m.legend(false)[0].1, "≥ 50 °C");
        assert!(Map::read(&answer("weather")).is_none(), "a kind of map this client does not know");
    }
    #[test] fn netmap_is_of_the_live_board_alone() {
        for (k, on) in [("0|/p/b.kicad_pcb", true), ("5|/p/b.kicad_pcb", true), ("1|/p/b.kicad_sch", false), ("0|/p/b.kicad_pcb|diff\nHEAD", false), ("", false)] { assert_eq!(fits(k), on, "{k}") }
    }
    #[test] fn netmap_names_do_not_cover_each_other() {
        let mut taken = vec![];
        assert_eq!(place((100., 100.), (50., 16.), 400., &mut taken), (110., 92.));
        assert_eq!(place((105., 102.), (50., 16.), 400., &mut taken), (115., 110.));
        assert_eq!(place((380., 50.), (50., 16.), 400., &mut taken), (320., 42.), "to the left at the edge");
    }
}
