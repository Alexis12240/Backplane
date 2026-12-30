//! A net's map over the board: its copper coloured by the volts lost in it or by its current density (the hub's kicad/copper_map.rs), or the whole
//! board by its estimated temperature (kicad/thermal.rs), asked for with `mgmt.power.map` from the Power panel. The hub decides the steps, the colours and the shapes (of a temperature, the picture); here they are painted over the dimmed plot, with the
//! source, the loads and the peak marked, and a legend. Paint only: the camera and what is lit stay as they are. The web draws the same (net-map.ts).
use super::{mgmt_power::{three, unit}, plot::View, plotview::{outline, TessKey}};
use crate::{hub::Command, i18n::tf, screens::settings::Secret, viewers::layers::{plan, Masks}, Backplane};
use gpui::{prelude::FluentBuilder as _, *};
use serde_json::{json, Value};
use std::{rc::Rc, time::{Duration, Instant}};

/// A layer's copper by step; the temperature is a picture of the board instead, with its left, top, right and bottom in micrometres.
pub struct Layer { pub layer: u32, pub steps: Vec<(usize, Vec<Vec<f32>>)>, pub picture: Option<(std::sync::Arc<RenderImage>, [f32; 4])> }
/// A layer's PNG, as solid as the map is painted.
fn picture(l: &Value, opacity: f32) -> Option<(std::sync::Arc<RenderImage>, [f32; 4])> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(l["png"].as_str()?).ok()?;
    let mut px = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    for p in px.pixels_mut() { p.0.swap(0, 2); p.0[3] = (p.0[3] as f32 * opacity).round() as u8; } // gpui's image container holds BGRA
    let at: Vec<f32> = l["box"].as_array()?.iter().filter_map(|n| n.as_f64().map(|n| n as f32)).collect();
    Some((std::sync::Arc::new(RenderImage::new(vec![image::Frame::new(px)])), at.try_into().ok()?))
}
/// What a mark is: the net's source, a load with its volts lost and amps, the densest current or the hottest point, or a part and the °C under it.
#[derive(Debug, PartialEq)]
pub enum What { Source(String), Load(String, f64, f64), Peak(f64), Part(String, f64), /** of a simulated case: the part at fault */ Fault(String), /** and one past its limit: the value, the limit, their unit */ Over(String, f64, f64, String) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Voltage, Current, /** its volts, and whether a hand can touch each part */ Touch, /** of the whole board: its net is empty */ Temperature }
pub struct Mark { pub at: (f32, f32), pub what: What, /** a wire's number: it stands over the wire, with no ring */ pub over: bool }
/// What a hand on a part meets, by the hub (kicad/cases.rs `touch`): "ok", "near" a limit, "hot", "volts" or "unknown", and its °C once settled.
pub struct Hand { pub part: String, pub say: String, pub c: Option<f64>, /** it was still warming when the solder melted */ pub more: bool, pub volts: Option<f64> }
pub struct Map { /** of a map of what can be touched, the worst first, and its limits: °C, volts dry and wet */ pub hands: Vec<Hand>, pub hand: [f64; 3], pub net: String, /** the simulated case it is of, a whole circuit: its volts are those each point is at */ pub case: String, pub kind: Kind, /** how solid the paint is: less than 1 for a map that covers the board */ pub opacity: f32, pub air: f64, pub steps: Vec<f64>, /** the legend's numbers and their places on it */ pub ticks: Vec<(f64, f32)>, dark: Vec<u32>, light: Vec<u32>, /** back to front */ pub layers: Vec<Layer>, pub marks: Vec<Mark>, /** the numbers of a current are amps along wires, which have no copper to be dense in */ pub amps: bool, /** of a case, on a sheet: whether it is the root, which a plot of no named file is */ main: bool, sheet: bool, /** each sheet of the schematic, by its file */ pub sheets: Vec<(String, Rc<Map>)>, /** the hub's own answer but the sheets, for SexyRendr to read (studio.rs); empty for a sheet and for the temperature, which it does not draw so */ pub raw: String, /** some of its copper is between the board's faces */ inner: bool }

impl Map {
    pub fn read(v: &Value) -> Option<Map> {
        let colours = |k: &str| -> Vec<u32> { v["colors"][k].as_array().into_iter().flatten().filter_map(|c| u32::from_str_radix(c.as_str()?.trim_start_matches('#'), 16).ok()).collect() };
        let nums = |r: &Value| -> Vec<f32> { r.as_array().into_iter().flatten().filter_map(|n| n.as_f64().map(|n| n as f32)).collect() };
        let opacity = v["opacity"].as_f64().unwrap_or(1.0) as f32;
        let layers = v["layers"].as_array()?.iter().rev().map(|l| Some(Layer { layer: l["layer"].as_u64()? as u32,
            steps: l["steps"].as_array()?.iter().map(|s| Some((s[0].as_u64()? as usize, s[1].as_array()?.iter().map(nums).collect()))).collect::<Option<_>>()?, picture: picture(l, opacity) })).collect::<Option<_>>()?;
        let hands: Vec<Hand> = v["marks"].as_array().into_iter().flatten().filter_map(|m| Some(Hand { part: m["pad"].as_str()?.into(), say: m["touch"].as_str()?.into(), c: m["c"].as_f64(), more: m["more"] == true, volts: m["volts_at"].as_f64() })).collect();
        let hand = ["c", "volts", "volts_wet"].map(|k| v["touch"][k].as_f64().unwrap_or(0.0));
        let marks = v["marks"].as_array().into_iter().flatten().filter(|m| m["touch"].is_null()).filter_map(|m| {
            let pad = || m["pad"].as_str().unwrap_or("").to_string();
            let what = if m["fault"] == true { What::Fault(pad()) } else if let Some(o) = m["over"].as_f64() { What::Over(pad(), o, m["limit"].as_f64()?, m["unit"].as_str()?.into()) } else if let Some(p) = m["peak"].as_f64() { What::Peak(p) } else if let Some(c) = m["celsius"].as_f64() { What::Part(pad(), c) } else if m["source"] == true { What::Source(pad()) } else { What::Load(pad(), m["volts"].as_f64()?, m["amps"].as_f64()?) };
            Some(Mark { at: (m["at"][0].as_f64()? as f32, m["at"][1].as_f64()? as f32), what, over: m["over_wire"] == true })
        }).collect();
        let kind = match v["kind"].as_str()? { "voltage" => Kind::Voltage, "current" => Kind::Current, "touch" => Kind::Touch, "temperature" => Kind::Temperature, _ => return None };
        let m = Map { hands, hand, net: v["net"].as_str()?.into(), case: v["case"].as_str().unwrap_or("").into(), kind, opacity, air: v["ambient_c"].as_f64().unwrap_or(0.0), steps: v["steps"].as_array()?.iter().filter_map(Value::as_f64).collect(), ticks: v["ticks"].as_array().into_iter().flatten().filter_map(|t| Some((t[0].as_f64()?, t[1].as_f64()? as f32))).collect(), dark: colours("dark"), light: colours("light"), layers, marks, amps: v["unit"] == "A", main: v["main"] == true, sheet: v["sheet"].is_string(), raw: if kind == Kind::Temperature || v["sheet"].is_string() { String::new() } else { let mut r = v.clone(); if let Some(o) = r.as_object_mut() { o.remove("sheets"); } r.to_string() },
            inner: v["layers"].as_array().into_iter().flatten().any(|l| !matches!(l["name"].as_str(), Some("F.Cu" | "B.Cu") | None)), // i18n-ok: KiCad's layer names
            sheets: v["sheets"].as_array().into_iter().flatten().filter_map(|s| Some((s["sheet"].as_str()?.to_string(), Rc::new(Map::read(s)?)))).collect() };
        (!m.steps.is_empty() && m.dark.len() == m.steps.len() && m.light.len() == m.steps.len()).then_some(m)
    }
    /// The box of each outline of a sheet but the arrows, left, top, right and bottom.
    fn wires(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        self.layers.iter().flat_map(|l| &l.steps).flat_map(|s| &s.1).filter(|r| r.len() > 6)
            .map(|r| r.chunks_exact(2).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]))
    }
    fn colours(&self, light: bool) -> &[u32] { if light { &self.light } else { &self.dark } }
    pub fn value(&self, v: f64) -> String { match self.kind { Kind::Voltage | Kind::Touch => unit(v, "V"), Kind::Current if self.amps => unit(v, "A"), Kind::Current => format!("{} A/mm²", three(v)), Kind::Temperature => format!("{} °C", three(v)) } } // i18n-ok: a value with its unit
    pub fn mark(&self, m: &Mark) -> String {
        match &m.what {
            What::Source(pad) => pad.clone(),
            What::Load(pad, volts, amps) => format!("{pad} {}", if self.kind == Kind::Voltage { unit(*volts, "V") } else { unit(*amps, "A") }).trim_start().to_string(), // i18n-ok: a pad and a value with its unit
            What::Peak(p) if self.kind == Kind::Temperature => format!("≈ {p:.0} °C"),
            What::Peak(p) => self.value(*p),
            What::Fault(name) => tf("gpui.mgmt.cases.fault", &[("what", name.clone().into())]),
            What::Over(name, v, l, u) => format!("{name} {} {} {}", unit(*v, u), if v < l { "<" } else { ">" }, unit(*l, u)), // i18n-ok: a part, its value and its limit
            What::Part(name, c) => format!("{name} ≈ {c:.0} °C"), // i18n-ok: a part and a value with its unit
        }
    }
    /// What its colours are of.
    fn title(&self) -> String {
        tf(match self.kind { Kind::Touch => "gpui.mgmt.touch.title", Kind::Voltage if !self.case.is_empty() => "gpui.mgmt.cases.at", Kind::Voltage => "gpui.mgmt.power.map.lost", Kind::Current if self.amps => "gpui.mgmt.cases.wires", Kind::Current => "gpui.mgmt.power.map.density", Kind::Temperature => "gpui.mgmt.power.map.temperature" }, &[])
    }
    /// What can be touched, as words: the parts not to, those to be careful with, and how many are fine or not known.
    fn touching(&self) -> Vec<(String, bool)> {
        let of = |say: &[&str]| -> Vec<String> { self.hands.iter().filter(|h| say.contains(&h.say.as_str())).map(|h| match h.c { Some(c) if h.say != "volts" => format!("{} {} {c:.0} °C", h.part, if h.more { ">" } else { "≈" }), _ => format!("{} {}", h.part, unit(h.volts.unwrap_or(0.0), "V")) }).collect() }; // i18n-ok: a part and a value with its unit
        let count = |say: &str| self.hands.iter().filter(|h| h.say == say).count() as u64;
        let mut out = vec![];
        for (say, key, bad) in [(&["volts", "hot"][..], "gpui.mgmt.touch.no", true), (&["near"][..], "gpui.mgmt.touch.near", false)] { let v = of(say); if !v.is_empty() { out.push((tf(key, &[("what", super::mgmt_power::few(&v).into())]), bad)) } }
        for (say, key) in [("ok", "gpui.mgmt.touch.ok"), ("unknown", "gpui.mgmt.touch.unknown")] { if count(say) > 0 { out.push((tf(key, &[("n", count(say).into())]), false)) } }
        if self.hands.iter().any(|h| h.more) { out.push((tf("gpui.mgmt.touch.melts", &[]), true)) }
        out
    }
    /// The marks as words, what is wrong first: each with whether it is.
    pub fn words(&self) -> Vec<(String, bool)> {
        if self.kind == Kind::Touch { return self.touching() }
        let rank = |m: &Mark| match m.what { What::Fault(_) => 0, What::Over(..) => 1, What::Source(_) => 2, What::Peak(_) => 3, _ => 4 };
        let mut all: Vec<&Mark> = self.marks.iter().filter(|m| !m.over && !matches!(m.what, What::Peak(_))).collect();
        all.sort_by_key(|m| rank(m));
        all.into_iter().map(|m| (self.mark(m), rank(m) < 2)).collect()
    }
    /// What stands beside the legend's ramp, and where (0 its foot, 1 its top): the foot of one that does not begin at zero holds all that is less, too.
    pub fn legend(&self) -> Vec<(f32, String)> {
        self.ticks.iter().map(|(v, at)| (*at, if *at == 0.0 && *v > 0.0 && self.kind != Kind::Temperature { format!("≤ {}", self.value(*v)) } else { self.value(*v) })).collect()
    }
}

/// The map asked for in the Power panel, and what the hub answered. `of`: the panel's data it was asked with (other data is another board or other
/// currents, and the map is asked for again; the one on show stays until then).
#[derive(Clone, Default, PartialEq)]
pub struct Want { /** empty for a case and for the temperature */ pub net: String, pub case: String, pub kind: String }
#[derive(Default)]
pub struct State {
    /** the panel's entry pressed while the hub was still working it out: shown when it is ready, unless something else is looked at first */ pub next: String, pub want: Option<Want>, of: Value, asked: Option<Instant>, map: Option<Rc<Map>> }

/// What a map paints on a plot: itself on the live board, a case's map of the sheet on that sheet of the schematic, nothing on Gerbers or a comparison.
fn on(map: &Rc<Map>, key: &str) -> Option<Rc<Map>> {
    if key.contains("|diff\n") { return None }
    let mut parts = key.splitn(3, '|');
    match (parts.next()?, parts.next()?, parts.next()?) {
        ("0" | "5", ..) => Some(map.clone()),
        ("1", root, file) => map.sheets.iter().find(|s| if file.is_empty() { s.1.main } else { s.0 == file || s.0.strip_prefix(root).is_some_and(|r| r.trim_start_matches('/') == file) }).map(|s| s.1.clone()),
        _ => None,
    }
}
fn send(app: &mut Backplane) {
    let of = app.screens.mgmt.data("power");
    let project = app.screens.mgmt.project.clone();
    let st = &mut app.screens.mgmt.power_map;
    let Some(want) = st.want.clone() else { return };
    st.of = of; st.asked = Some(Instant::now());
    let _ = app.tx.try_send(Command::Rpc("mgmt.power.map".into(), Secret(json!({"project": project, "net": want.net, "case": want.case, "kind": want.kind})), "power-map"));
}
/// A press on Voltage or Current: that map, or none when it is the one on.
pub fn toggle(app: &mut Backplane, net: &str, case: &str, kind: &str) {
    let want = Some(Want { net: net.into(), case: case.into(), kind: kind.into() });
    app.screens.mgmt.power_map.next.clear();
    if app.screens.mgmt.power_map.want == want { app.screens.mgmt.power_map = State::default(); return }
    app.screens.mgmt.power_map.want = want;
    send(app);
}
/// While the panel is drawn: the map asked for again when the hub worked the nets out anew, gone when its net has no numbers any more.
pub fn follow(app: &mut Backplane, d: &Value) {
    let st = &app.screens.mgmt.power_map;
    let Some(Want { net, case, kind }) = &st.want else { return };
    if st.of == *d { return }
    let has = if !case.is_empty() { d["cases"]["rows"].as_array().into_iter().flatten().any(|r| r["case"] == case.as_str()) } else if kind == "temperature" { d["thermal"]["status"] == "estimated" } else { d["rows"].as_array().into_iter().flatten().any(|r| r["net"] == net.as_str() && r["status"] == "computed") };
    if has { send(app) } else { app.screens.mgmt.power_map = State::default() }
}
/// The hub's answer: for what is asked for now, else let go.
pub fn got(app: &mut Backplane, v: &Value) {
    let took = app.screens.mgmt.power_map.asked.map_or(Duration::ZERO, |t| t.elapsed()).as_millis() as u64;
    let (r, project) = (&v["result"], app.screens.mgmt.project.clone());
    eprintln!("GPUI_LOG {}", json!({"event": "power_map", "ok": v["ok"], "net": r["net"], "case": r["case"], "kind": r["kind"], "ms": took, "error": v["error"]}));
    let st = &mut app.screens.mgmt.power_map;
    let Some(Want { net, case, kind }) = &st.want else { return };
    if v["ok"] == true {
        // (a film stands until the map that takes its place is here)
        if app.screens.mgmt.power_steps.is_some() && r["case"] == case.as_str() { app.screens.mgmt.power_film = None }
        if r["net"] == net.as_str() && r["case"].as_str().unwrap_or("") == case && r["kind"] == kind.as_str() && r["project"] == project.as_str() { st.map = Map::read(r).map(Rc::new); }
        return
    }
    *st = State::default();
    app.screens.mgmt.error = crate::hub::rpc_error(v);
}
/// The map to paint on this plot: only while the Power panel is the one open beside it.
pub fn shown(m: &super::mgmt::Mgmt, key: &str) -> Option<Rc<Map>> { if m.peek()["open"] == "power" { on(m.power_map.map.as_ref()?, key) } else { None } }

/// The map for SexyRendr to put on the board's own copper: a net's or a case's, while the Power panel is open beside it.
pub fn solid(m: &super::mgmt::Mgmt) -> Option<Rc<Map>> { m.power_map.map.as_ref().filter(|x| m.peek()["open"] == "power" && !x.raw.is_empty()).cloned() }
/// The legend of a circuit at work.
pub fn run_ticks(r: &crate::viewers::heatfilm::Run) -> Vec<(f32, String)> { apart(r.ticks.iter().map(|(v, at)| (*at, if r.volts { unit(*v, "V") } else { format!("{} A/mm²", three(*v)) })).collect(), 0.2) } // i18n-ok: a value with its unit
impl State { /// The map asked for is the one on show.
    pub fn here(&self) -> bool { self.want.as_ref().zip(self.map.as_ref()).is_some_and(|(w, m)| w.case == m.case && w.net == m.net && match m.kind { Kind::Voltage => "voltage", Kind::Current => "current", Kind::Touch => "touch", Kind::Temperature => "temperature" } == w.kind) } }
/// The numbers of a scale that stand at least `gap` of it apart; its two ends come first.
fn apart(all: Vec<(f32, String)>, gap: f32) -> Vec<(f32, String)> {
    let Some(end) = all.last().map(|t| t.0) else { return all };
    let mut last = f32::MIN;
    all.into_iter().filter(|(at, _)| { let keep = *at == end || at - last >= gap && end - at >= gap; if keep { last = *at } keep }).collect()
}
/// The row under the 3D view while it wears a map: what the colours are, their scale, and what the marks say.
pub fn bar(map: &Map, light: bool) -> AnyElement {
    let c = |n: &str| crate::theme::color(light, n);
    let (size, tall) = (crate::scale::tpx(12.), crate::scale::tpx(18.));
    // (as SexyRendr has it: on its own ground, whatever the theme)
    let ramp = div().flex().h(px(9.)).children(map.dark.iter().map(|x| div().flex_1().h_full().bg(rgb(*x))));
    let ticks = apart(map.legend(), 0.2).into_iter().map(|(at, t)| div().absolute().top(px(11.)).map(|d| if at < 0.1 { d.left_0() } else if at > 0.9 { d.right_0() } else { d.left(relative(at)).ml(px(-14.)) }).whitespace_nowrap().text_size(crate::scale::tpx(10.)).text_color(c("dim")).child(t));
    let words = map.words().into_iter().take(12).map(|(t, bad)| div().flex_shrink_0().whitespace_nowrap().text_color(c(if bad { "bad" } else { "text" })).when(bad, |d| d.font_weight(FontWeight::BOLD)).child(t));
    crate::ui::with_rect(div().id("solid-map"), || "solid-map".to_string()).w_full().flex_none().p_2().flex().flex_col().gap_1().bg(c("panel")).border_1().border_color(c("line")).text_size(size).text_color(c("text"))
        .child(div().flex().items_center().gap_3()
            .child(div().flex_shrink_0().whitespace_nowrap().font_weight(FontWeight::BOLD).child(map.title()))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(c("dim")).child(if map.case.is_empty() { map.net.clone() } else { map.case.clone() })))
        .child(div().relative().w_full().max_w(px(560.)).h(px(26.)).child(ramp).children(ticks))
        // a row of one height: SexyRendr's window above it must not change its size with the words
        .child(div().h(tall * 2.).line_height(tall).overflow_hidden().flex().flex_wrap().gap_x_4().children(words))
        .child(div().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(if map.kind == Kind::Touch { tf("gpui.mgmt.touch.note", &[("c", format!("{:.0}", map.hand[0]).into()), ("v", format!("{:.0}", map.hand[1]).into()), ("wet", format!("{:.0}", map.hand[2]).into())]) } else if map.inner { format!("{} {}", tf("gpui.mgmt.power.map.through", &[]), tf("gpui.mgmt.power.map.outer", &[])) } else { tf("gpui.mgmt.power.map.through", &[]) })).into_any_element() // i18n-ok: two sentences of the catalog
}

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
    // (a schematic is there to be read under its numbers)
    window.paint_quad(fill(b, if map.sheet { dim.opacity(0.6) } else { dim }));
    let moved = point(px(moved.0), px(moved.1));
    let order = plan(&map.layers.iter().map(|l| l.layer).collect::<Vec<_>>(), masks);
    // a map that lets the board through is painted of the topmost layer alone, or two would mix into a colour of neither
    let from = if map.opacity < 1.0 { order.len().saturating_sub(1) } else { 0 };
    for (i, fade) in order.into_iter().skip(from) {
        if let Some((data, [x0, y0, x1, y1])) = &map.layers[i].picture {
            let at = |x, y| { let p = v.to_px(x, y, w, h); point(b.origin.x + px(p.0), b.origin.y + px(p.1)) };
            let _ = window.paint_image(Bounds::from_corners(at(*x0, *y0), at(*x1, *y1)), Corners::default(), data.clone(), 0, false);
        }
        for (step, path) in &tess.layers[i] { let mut c = rgb(map.colours(light)[(*step).min(map.steps.len() - 1)]); c.a = fade * map.opacity; window.paint_path_at(path, moved, c); }
    }
    marks(window, cx, map, v, b, light);
    legend(window, cx, map, b, light, net_color);
    tess
}
/// Where a name goes beside its ring: to the right, or the left near the edge, else the nearest free height up or down on either side.
/// `taken`: the rings and the names already there.
pub fn place(at: (f32, f32), size: (f32, f32), w: f32, taken: &mut Vec<[f32; 4]>) -> (f32, f32) {
    let (right, left) = (at.0 + 13., at.0 - 13. - size.0);
    let sides = if right + size.0 > w { [left, right] } else { [right, left] };
    let spot = |k: usize, x: f32| (x, at.1 - size.1 / 2. + (size.1 + 2.) / 2. * (k.div_ceil(2) as f32) * if k % 2 == 1 { -1. } else { 1. });
    let free = |(x, y): (f32, f32)| x >= 0. && x + size.0 <= w && !taken.iter().any(|t| x < t[2] && x + size.0 > t[0] && y < t[3] && y + size.1 > t[1]);
    let (x, y) = (0..60).flat_map(|k| sides.map(|x| spot(k, x))).find(|p| free(*p)).unwrap_or((sides[0], at.1 - size.1 / 2.));
    taken.push([x, y, x + size.0, y + size.1]);
    (x, y)
}
/// Where a wire's number goes: over the middle of the wire, or under it, else as a name.
pub fn over(at: (f32, f32), size: (f32, f32), w: f32, taken: &mut Vec<[f32; 4]>) -> (f32, f32) {
    let x = at.0 - size.0 / 2.;
    let free = |y: &f32| x >= 0. && x + size.0 <= w && !taken.iter().any(|t| x < t[2] && x + size.0 > t[0] && *y < t[3] && y + size.1 > t[1]);
    let Some(y) = [at.1 - size.1 - 6., at.1 + 6.].into_iter().find(free) else { return place(at, size, w, taken) };
    taken.push([x, y, x + size.0, y + size.1]);
    (x, y)
}
fn marks(window: &mut Window, cx: &mut App, map: &Map, v: &View, b: Bounds<Pixels>, light: bool) {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let (plain, plate): (Hsla, Hsla) = if light { (rgb(0x1b1d21).into(), rgba(0xffffffe0).into()) } else { (rgb(0xeef1f5).into(), rgba(0x0c0e12dc).into()) };
    let mut on: Vec<(&Mark, (f32, f32))> = map.marks.iter().map(|m| (m, v.to_px(m.at.0, m.at.1, w, h))).filter(|(_, c)| c.0 >= -20. && c.1 >= -20. && c.0 <= w + 20. && c.1 <= h + 20.).collect();
    // (the wires' numbers first: the rest goes where they and the wires leave room)
    on.sort_by_key(|(m, _)| !m.over);
    let mut taken: Vec<[f32; 4]> = on.iter().filter(|(m, _)| !m.over).map(|(m, c)| { let r = if matches!(m.what, What::Fault(_)) { 11. } else { 6. }; [c.0 - r, c.1 - r, c.0 + r, c.1 + r] }).collect();
    if map.sheet { taken.extend(map.wires().map(|[x0, y0, x1, y1]| { let (a, b) = (v.to_px(x0, y0, w, h), v.to_px(x1, y1, w, h)); [a.0, a.1, b.0, b.1] })) }
    let ink = |m: &Mark| if matches!(m.what, What::Fault(_) | What::Over(..)) { crate::theme::color(light, "bad").into() } else { plain };
    let to = |p: (f32, f32)| point(b.origin.x + px(p.0), b.origin.y + px(p.1));
    let th = crate::scale::tpx(16.); let hi = f32::from(th);
    let names: Vec<(String, f32, (f32, f32))> = on.iter().map(|(m, c)| {
        let text = map.mark(m);
        let tw = say(window, cx, text.clone(), false, plain, None, th) + 8.;
        let at = if m.over { over(*c, (tw, hi), w, &mut taken) } else { place(*c, (tw, hi), w, &mut taken) };
        (text, tw, at)
    }).collect();
    // a name that had to move away is tied to its ring; the ties lie under the rings, the rings under the names
    for ((m, c), (_, tw, at)) in on.iter().zip(&names) {
        let mid = at.1 + hi / 2.;
        if (mid - c.1).abs() <= if m.over { hi } else { 1. } { continue }
        let mut line = PathBuilder::stroke(px(1.));
        line.move_to(to(*c)); line.line_to(to((if at.0 > c.0 { at.0 } else { at.0 + tw }, mid)));
        if let Ok(p) = line.build() { window.paint_path(p, ink(m)) }
    }
    for (m, c) in on.iter().filter(|(m, _)| !m.over) {
        let (ink, fault): (Hsla, bool) = (ink(m), matches!(m.what, What::Fault(_)));
        let disc = |r: f32| Bounds { origin: to((c.0 - r, c.1 - r)), size: gpui::size(px(2. * r), px(2. * r)) };
        // (a ring that shows the part at fault inside it)
        if fault { window.paint_quad(quad(disc(10.), px(10.), transparent_black(), px(2.5), ink, BorderStyle::Solid)); } else { window.paint_quad(fill(disc(6.), ink).corner_radii(px(6.))); }
        if !fault && !matches!(m.what, What::Source(_)) { window.paint_quad(fill(disc(4.), plate.alpha(1.0)).corner_radii(px(4.))); }
    }
    for ((m, _), (text, tw, at)) in on.iter().zip(names) {
        let o = to(at);
        window.paint_quad(fill(Bounds { origin: o, size: gpui::size(px(tw), th) }, plate));
        say(window, cx, text, false, ink(m), Some(point(o.x + px(4.), o.y)), th);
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
/// The legend at the board's corner: what the colours are of, the net, and the ramp of colours with its numbers. `up`: above another legend already there.
fn legend(window: &mut Window, cx: &mut App, map: &Map, b: Bounds<Pixels>, light: bool, up: bool) {
    let c = |n: &str| -> Hsla { crate::theme::color(light, n).into() };
    let (row, pad, tall) = (crate::scale::tpx(15.), px(8.), crate::scale::tpx(136.));
    let head = [(map.title(), c("text")),
        (if map.kind == Kind::Temperature { tf("gpui.mgmt.thermal.air", &[("c", three(map.air).into())]) } else if !map.case.is_empty() { map.case.clone() } else { map.net.clone() }, c("dim"))];
    let ticks = map.legend();
    let mut wide = 0f32;
    for (i, (t, ink)) in head.iter().enumerate() { wide = wide.max(say(window, cx, t.clone(), i == 0, *ink, None, row)) }
    for (_, t) in &ticks { wide = wide.max(say(window, cx, t.clone(), false, c("text"), None, row) + 23.) }
    let (w, h) = (px(wide) + pad * 2., row * 3. + tall + pad * 1.5);
    let o = point(b.right() - px(8.) - w, b.bottom() - px(if up { 56. } else { 8. }) - h);
    window.paint_quad(quad(Bounds { origin: o, size: gpui::size(w, h) }, px(0.), c("panel"), px(1.), c("rule"), BorderStyle::Solid));
    let (x, mut y) = (o.x + pad, o.y + pad / 2.);
    for (i, (t, ink)) in head.into_iter().enumerate() { say(window, cx, t, i == 0, ink, Some(point(x, y)), row); y += row; }
    // the ramp, foot down: each colour's band runs on under the one above it, so no line shows between two
    let foot = y + row / 2. + px(2.) + tall;
    let colours = map.colours(light);
    for (i, col) in colours.iter().enumerate() {
        let up = tall * (i as f32 / colours.len() as f32);
        window.paint_quad(fill(Bounds { origin: point(x, foot - tall), size: gpui::size(px(14.), tall - up) }, rgb(*col)));
    }
    for (at, t) in ticks {
        let y = foot - tall * at;
        window.paint_quad(fill(Bounds { origin: point(x + px(14.), y), size: gpui::size(px(5.), px(1.)) }, c("dim")));
        say(window, cx, t, false, c("text"), Some(point(x + px(23.), y - row / 2.)), row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test] fn a_scale_in_a_row_has_no_number_over_another() {
        let all = |v: &[f32]| v.iter().map(|x| (*x, String::new())).collect::<Vec<_>>();
        let at = |v: &[f32]| apart(all(v), 0.2).into_iter().map(|t| t.0).collect::<Vec<_>>();
        assert_eq!(at(&[0.0, 0.1, 0.35, 0.5, 0.65, 0.9, 1.0]), [0.0, 0.35, 0.65, 1.0]);
        assert_eq!((at(&[0.5]), at(&[])), (vec![0.5], vec![]));
    }
    fn answer(kind: &str) -> Value {
        json!({"net": "P", "kind": kind, "steps": [0.0, 0.01, 0.02], "ticks": [[if kind == "voltage" { 0.0 } else { 0.01 }, 0.0], [0.02, 0.8]], "colors": {"dark": ["#000001", "#000002", "#000003"], "light": ["#000004", "#000005", "#000006"]}, "peak": 0.025,
            "layers": [{"layer": 12, "name": "F.Cu", "steps": [[0, [[0, 0, 1000, 0, 1000, 1000]]], [2, [[0, 0, 500, 0, 500, 500]]]]}, {"layer": 5, "name": "B.Cu", "steps": []}],
            "marks": [{"at": [0, 0], "pad": "J1.1", "source": true, "amps": null, "volts": 0.0}, {"at": [1000, 0], "pad": "U1.4", "source": false, "amps": 0.25, "volts": 0.025}]})
    }
    #[test] fn netmap_reads_the_hubs_answer_back_to_front() {
        let m = Map::read(&answer("voltage")).unwrap();
        assert_eq!(m.layers.iter().map(|l| l.layer).collect::<Vec<_>>(), [5, 12]);
        assert_eq!(m.layers[1].steps[1], (2, vec![vec![0., 0., 500., 0., 500., 500.]]));
        assert_eq!(m.marks.iter().map(|k| m.mark(k)).collect::<Vec<_>>(), ["J1.1", "U1.4 25 mV"]);
        assert_eq!(m.legend(), [(0.0, "0 V".to_string()), (0.8, "20 mV".into())]);
        let c = Map::read(&answer("current")).unwrap();
        assert_eq!((c.mark(&c.marks[1]), c.legend()[0].clone()), ("U1.4 250 mA".into(), (0.0, "≤ 0.01 A/mm²".into())));
        let mut short = answer("voltage"); short["colors"]["dark"] = json!(["#000001"]); assert!(Map::read(&short).is_none(), "a colour for each step");
    }
    #[test] fn netmap_of_the_temperature_names_the_parts_and_lets_the_board_through() {
        let mut v = answer("temperature");
        for (k, x) in [("net", json!("")), ("steps", json!([40.0, 45.0, 50.0])), ("opacity", json!(0.72)), ("ambient_c", json!(30.0)), ("peak", json!(53.4)),
            ("marks", json!([{"at": [0, 0], "pad": "U1", "celsius": 51.6}, {"at": [9, 9], "peak": 53.4, "layer": 12}]))] { v[k] = x }
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg=="; // one pixel, red
        v["layers"] = json!([{"layer": 12, "name": "F.Cu", "steps": [], "png": png, "box": [0, 0, 1000, 2000]}]);
        let m = Map::read(&v).unwrap();
        let (data, at) = m.layers[0].picture.as_ref().unwrap();
        assert_eq!((data.as_bytes(0).unwrap(), *at), (&[0, 0, 255, 184][..], [0., 0., 1000., 2000.]));
        assert_eq!(m.legend()[0].1, "0.01 °C");
        assert_eq!((m.kind, m.opacity, m.air), (Kind::Temperature, 0.72, 30.0));
        assert_eq!(m.marks.iter().map(|k| m.mark(k)).collect::<Vec<_>>(), ["U1 ≈ 52 °C", "≈ 53 °C"]);
        assert!(Map::read(&answer("weather")).is_none(), "a kind of map this client does not know");
    }
    #[test] fn netmap_of_a_case_names_the_fault_and_what_is_past_its_limit() {
        let mut v = answer("voltage");
        v["net"] = json!(""); v["case"] = json!("C1 shorted");
        v["marks"] = json!([{"at": [0, 0], "pad": "C1", "fault": true}, {"at": [0, 0], "pad": "U3", "over": 8.4, "limit": 2.0, "unit": "W"}, {"at": [0, 0], "pad": "C2", "over": -12.0, "limit": -1.0, "unit": "V"}, {"at": [0, 0], "pad": "VCC", "volts": 0.5, "amps": 0.75}]);
        let m = Map::read(&v).unwrap();
        assert_eq!((m.case.as_str(), &m.marks[0].what), ("C1 shorted", &What::Fault("C1".into())));
        assert_eq!(m.marks[1..].iter().map(|k| m.mark(k)).collect::<Vec<_>>(), ["U3 8.4 W > 2 W", "C2 -12 V < -1 V", "VCC 500 mV"]);
    }
    #[test] fn netmap_is_of_the_live_board_alone() {
        let m = Rc::new(Map::read(&answer("voltage")).unwrap());
        for (k, is) in [("0|/p|", true), ("5|/p|/p/b.kicad_pcb", true), ("1|/p|", false), ("0|/p|diff\nHEAD", false), ("", false)] { assert_eq!(on(&m, k).is_some(), is, "{k}") }
    }
    #[test] fn netmap_of_a_case_has_each_sheet_in_amps() {
        let (mut v, mut s) = (answer("current"), answer("current"));
        s["sheet"] = json!("/p/b.kicad_sch"); s["unit"] = json!("A"); s["main"] = json!(true); v["sheets"] = json!([s]);
        let m = Rc::new(Map::read(&v).unwrap());
        let sheet = on(&m, "1|/p|").unwrap();
        for k in ["1|/p|/p/b.kicad_sch", "1|/p|b.kicad_sch"] { assert!(Rc::ptr_eq(&on(&m, k).unwrap(), &sheet), "{k}") }
        assert_eq!((sheet.value(0.25), m.value(0.25)), ("250 mA".into(), "0.25 A/mm²".into()));
        assert_eq!(sheet.wires().count(), 0, "outlines of three points are arrows");
        assert!(on(&m, "1|/p|/p/other.kicad_sch").is_none() && on(&m, "1|/p|diff\nHEAD").is_none());
        assert!(Rc::ptr_eq(&on(&m, "0|/p|").unwrap(), &m));
    }
    #[test] fn netmap_names_do_not_cover_each_other() {
        let mut taken = vec![];
        assert_eq!(place((100., 100.), (50., 16.), 400., &mut taken), (113., 92.));
        assert_eq!(place((380., 50.), (50., 16.), 400., &mut taken), (317., 42.), "to the left at the edge");
        assert_eq!((over((200., 200.), (50., 16.), 400., &mut taken), over((200., 200.), (50., 16.), 400., &mut taken)), ((175., 178.), (175., 206.)), "over the wire, then under it");
        for i in 0..12 { place((100. + i as f32, 100. + (i * 5 % 7) as f32), (120., 16.), 400., &mut taken); }
        for (i, a) in taken.iter().enumerate() { for b in &taken[i + 1..] { assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "{a:?} covers {b:?}") } }
    }
}
