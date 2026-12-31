//! The parts of a simulated circuit worked by hand on the 3D page (`mgmt.power.live`, the hub's kicad/livesim.rs): a button pressed, a switch thrown, a
//! potentiometer turned, the supply pulled out. The hub runs the circuit and says what it does; this takes the hand there and shows what comes back.
use super::settings::Secret;
use crate::{hub::Command, i18n::{tf, trs}, theme, Backplane};
use gpui::*;
use gpui::prelude::FluentBuilder;
use serde_json::{json, Value};
use std::{sync::Arc, time::{Duration, Instant}};

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
/// The least time a press lasts: a click is let go before the circuit, or an eye, has seen it.
const PRESS: Duration = Duration::from_millis(140);
/// How far the pointer goes for a whole turn of what turns, px.
const WHOLE: f64 = 220.0;

/// A circuit being worked. `turn` tells one from another, for the answers still on their way.
pub struct Live { pub case: String, project: String, turn: u64, /** the hub's picture, for SexyRendr (studio.rs `show_over`) */ pub picture: Option<Arc<str>>,
    acts: Vec<Value>, pub at: Vec<f64>, /** what it does, as last told, and which telling that is */ now: Value, seq: u64, /** the part a hand has hold of, where it stood, and since when */ held: Option<(usize, f64, Instant)>, drawn: Instant }

/// What a press on a part comes to: where it goes when the hand goes down, moves by `way` (of a whole turn), and lets go. None: it stays.
pub fn goes(does: &str, from: f64, hand: Hand) -> Option<f64> {
    match (does, hand) {
        ("press", Hand::Down) => Some(1.0), ("press", Hand::Up) => Some(0.0),
        ("throw" | "plug", Hand::Down) => Some(if from > 0.5 { 0.0 } else { 1.0 }),
        ("turn", Hand::Moved(way)) => Some((from + way).clamp(0.0, 1.0)),
        _ => None,
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hand { Down, Moved(f64), Up }

pub fn on(m: &super::mgmt::Mgmt) -> Option<&Live> { m.power_live.as_ref().filter(|l| l.project == m.project) }
/// Whether the 3D page has a circuit to be worked.
pub fn ready(m: &super::mgmt::Mgmt) -> bool { on(m).is_some_and(|l| l.picture.is_some()) }

fn ask(app: &Backplane, mut p: Value, tag: &'static str) {
    p["project"] = json!(app.screens.mgmt.power_live.as_ref().map(|l| l.project.clone()).unwrap_or_default());
    let _ = app.tx.try_send(Command::Rpc("mgmt.power.live".into(), Secret(p), tag));
}
pub fn start(app: &mut Backplane, case: &str) {
    stop(app);
    let turn = app.screens.mgmt.power_live_n + 1;
    app.screens.mgmt.power_live_n = turn;
    app.screens.mgmt.power_live = Some(Live { case: case.into(), project: app.screens.mgmt.project.clone(), turn, picture: None, acts: vec![], at: vec![], now: Value::Null, seq: 0, held: None, drawn: Instant::now() });
    ask(app, json!({"do": "start", "case": case}), "power-live");
}
pub fn stop(app: &mut Backplane) {
    if app.screens.mgmt.power_live.is_none() { return }
    ask(app, json!({"do": "stop"}), "power-live-set");
    app.screens.mgmt.power_live = None;
    super::sound::tone(None);
}
/// What sounds now, Hz: the first sounder that does.
fn sounds(now: &Value) -> Option<u32> { now["answers"].as_object()?.values().find_map(|a| (a["is"] == "tone").then(|| a["at"].as_f64()).flatten().filter(|h| *h > 0.0).map(|h| h.round() as u32)) }
/// A current as it is told: under a microamp is none.
fn seen(amps: f64) -> f64 { if amps.abs() < 1e-6 { 0.0 } else { amps } }
/// What a part answers, in words: `K1 pulled in`.
fn answer(r: &str, a: &Value) -> String {
    let at = a["at"].as_f64().unwrap_or(0.0);
    let with = |key: &str| tf(key, &[("a", super::mgmt_power::unit(seen(a["amps"].as_f64().unwrap_or(0.0)), "A").into()), ("v", super::mgmt_power::unit((a["volts"].as_f64().unwrap_or(0.0) * 1e3).round() / 1e3, "V").into()),
        ("w", super::mgmt_power::unit(a["watts"].as_f64().unwrap_or(0.0), "W").into()), ("m", super::mgmt_power::unit(a["most"].as_f64().unwrap_or(0.0), if a["is"] == "load" { "W" } else { "V" }).into())]);
    let is = match s(a, "is") {
        "diode" => with(if at > 0.0 { "gpui.mgmt.live.conducts" } else if at < 0.0 { "gpui.mgmt.live.holds" } else { "gpui.mgmt.live.blocks" }),
        "bjt" | "fet" => with(if at > 0.75 { "gpui.mgmt.live.on" } else if at > 0.0 { "gpui.mgmt.live.part" } else { "gpui.mgmt.live.off" }),
        "reg" => tf(if at > 2.5 { "gpui.mgmt.live.hot" } else if at > 1.5 { "gpui.mgmt.live.limit" } else if at > 0.5 { "gpui.mgmt.live.steady" } else { "gpui.mgmt.live.low" }, &[]),
        "charge" => with(if at > 0.0 { "gpui.mgmt.live.strained" } else if at < 0.0 { "gpui.mgmt.live.reversed" } else { "gpui.mgmt.live.charged" }),
        "load" => with("gpui.mgmt.live.loaded"),
        "rail" => tf(if at > 0.5 { "gpui.mgmt.live.top" } else if at < -0.5 { "gpui.mgmt.live.bottom" } else { "gpui.mgmt.live.linear" }, &[]),
        "out" => tf(if at > 0.5 { "gpui.mgmt.live.high" } else { "gpui.mgmt.live.lowout" }, &[]),
        "arm" => tf(if at > 0.5 { "gpui.mgmt.live.arm" } else { "gpui.mgmt.live.free" }, &[]),
        "tone" if at > 0.0 => tf("gpui.mgmt.live.tone", &[("n", super::mgmt_power::unit(at, "Hz").into())]),
        "tone" => tf("gpui.mgmt.live.quiet", &[]),
        "rpm" => tf("gpui.mgmt.live.rpm", &[("n", format!("{:.0}", (at / 10.0).round() * 10.0).into())]),
        "mcu" if a["amps"].is_number() && at > 0.0 => tf("gpui.mgmt.live.pinpast", &[("a", super::mgmt_power::unit(seen(a["amps"].as_f64().unwrap_or(0.0)), "A").into()), ("m", super::mgmt_power::unit(a["most"].as_f64().unwrap_or(0.0), "A").into())]),
        "mcu" => tf(if at > 2.5 { "gpui.mgmt.live.lost" } else if at > 0.5 { "gpui.mgmt.live.running" } else { "gpui.mgmt.live.unfed" }, &[]) + &(match s(a, "says") { "" => String::new(), l => format!(", “{l}”") }), // i18n-ok: what it wrote, as it wrote it
        "screen" => tf(if at > 1.5 { "gpui.mgmt.live.showing" } else if at > 0.5 { "gpui.mgmt.live.dark" } else { "gpui.mgmt.live.unfed" }, &[]),
        _ => tf(if at > 0.5 { "gpui.mgmt.live.open" } else { "gpui.mgmt.live.whole" }, &[]),
    };
    let hot = a["degc"].as_f64().map(|c| format!(", {c:.0} °C")).unwrap_or_default(); // i18n-ok: a number and its unit
    format!("{r}: {is}{hot}") // i18n-ok: a name and what it does
}
fn next(app: &Backplane) { if let Some(l) = &app.screens.mgmt.power_live { ask(app, json!({"do": "next", "since": l.seq}), "power-live-next") } }

/// The hub's answers. True: the window is to be drawn again.
pub fn got(app: &mut Backplane, tag: &str, v: &Value, cx: &mut Context<Backplane>) -> bool {
    if tag == "power-live-set" { return false }
    let Some(l) = &mut app.screens.mgmt.power_live else { return false };
    let r = &v["result"];
    let error = if v["ok"] != true { crate::hub::rpc_error(v) } else { s(r, "error").to_string() };
    if !error.is_empty() || r["over"] == true {
        // (an answer to the circuit before this one says nothing of this one)
        if tag == "power-live-next" && l.picture.is_none() { return false }
        eprintln!("GPUI_LOG {}", json!({"event": "power_live", "error": error}));
        app.screens.mgmt.power_live = None;
        super::sound::tone(None);
        if !error.is_empty() && error != "over" { app.screens.mgmt.error = error }
        return true
    }
    if tag == "power-live" {
        if s(r, "case") != l.case { return false }
        l.acts = r["acts"].as_array().cloned().unwrap_or_default();
        l.at = l.acts.iter().map(|a| a["at"].as_f64().unwrap_or(0.0)).collect();
        l.picture = Some(r.to_string().into());
        eprintln!("GPUI_LOG {}", json!({"event": "power_live", "acts": l.acts}));
        next(app);
        super::mgmt_power::to_3d(app, cx);
        return true
    }
    if l.picture.is_none() { return false }
    let seq = r["seq"].as_u64().unwrap_or(0);
    let new = seq != l.seq;
    l.seq = seq;
    if new && r["nets"].is_object() {
        l.now = r.clone();
        super::sound::tone(sounds(r));
        app.screens.studio.tell(&format!("now {}", json!({"nets": r["nets"], "lights": r["lights"], "screens": r["screens"]}))); // i18n-ok: renderer protocol
    }
    next(app);
    // the numbers under the view: as often as they can be read, once there is one
    let up = app.screens.studio.up();
    let Some(l) = &mut app.screens.mgmt.power_live else { return false };
    let due = new && up && l.drawn.elapsed() > Duration::from_millis(100);
    if due { l.drawn = Instant::now() }
    due
}
/// The picture has been given to a renderer: where everything stands goes after it.
pub fn given(l: &Live) -> Vec<String> {
    let mut out: Vec<String> = (0..l.acts.len()).map(|n| pose(l, n)).collect();
    if l.now.is_object() { out.push(format!("now {}", json!({"nets": l.now["nets"], "lights": l.now["lights"], "screens": l.now["screens"]}))) } // i18n-ok: renderer protocol
    out
}
/// Where a part's piece stands, for the renderer: how far in, mm, and how far round from where its model has it, degrees.
fn pose(l: &Live, n: usize) -> String {
    let (a, at) = (&l.acts[n], l.at[n]);
    format!("pose {} {} {}", s(a, "ref"), a["down_mm"].as_f64().unwrap_or(0.0) * at, a["turn_deg"].as_f64().unwrap_or(0.0) * (at - 0.5)) // i18n-ok: renderer protocol
}
fn put(app: &mut Backplane, n: usize, to: f64) {
    let Some(l) = &mut app.screens.mgmt.power_live else { return };
    if l.at.get(n).is_none_or(|at| (at - to).abs() < 1e-4) { return }
    l.at[n] = to;
    let pose = pose(l, n);
    app.screens.studio.tell(&pose);
    eprintln!("GPUI_LOG {}", json!({"event": "power_live_set", "n": n, "to": to}));
    ask(app, json!({"do": "set", "n": n, "to": to}), "power-live-set");
}
pub fn hand(app: &mut Backplane, n: Option<usize>, hand: Hand, cx: &mut Context<Backplane>) {
    let Some(l) = &mut app.screens.mgmt.power_live else { return };
    if hand == Hand::Down { l.held = n.filter(|n| *n < l.acts.len()).map(|n| (n, l.at[n], Instant::now())) }
    let Some((n, from, since)) = l.held else { return };
    let to = goes(s(&l.acts[n], "does"), from, hand);
    let (turn, left) = (l.turn, PRESS.saturating_sub(since.elapsed()));
    if hand == Hand::Up { l.held = None }
    if let Some(to) = to {
        if hand == Hand::Up && !left.is_zero() {
            cx.spawn(async move |weak, cx| {
                cx.background_executor().timer(left).await;
                let _ = weak.update(cx, |app, cx| { if app.screens.mgmt.power_live.as_ref().is_some_and(|l| l.turn == turn && l.held.is_none_or(|h| h.0 != n)) { put(app, n, to); app.ui_epoch += 1; cx.notify() } });
            }).detach();
        } else { put(app, n, to) }
    }
    app.ui_epoch += 1; cx.notify();
}
/// Whether what the renderer says is of a hand on a part: `down REF` (or none), `drag DX DY`, `up`.
pub fn of_hand(said: &str) -> bool { matches!(said.split(' ').next(), Some("down" | "drag" | "up")) }
pub fn event(app: &mut Backplane, said: &str, cx: &mut Context<Backplane>) {
    let mut w = said.split(' ');
    match w.next() {
        Some("down") => { let r = w.next().unwrap_or(""); let n = on(&app.screens.mgmt).and_then(|l| l.acts.iter().position(|a| s(a, "ref") == r)); hand(app, n, Hand::Down, cx) }
        Some("drag") => { let x: f64 = w.next().and_then(|x| x.parse().ok()).unwrap_or(0.0); let y: f64 = w.next().and_then(|y| y.parse().ok()).unwrap_or(0.0); hand(app, None, Hand::Moved((x - y) / WHOLE), cx) }
        Some("up") => hand(app, None, Hand::Up, cx),
        _ => {}
    }
}

/// How a part stands, in words.
fn stands(a: &Value, at: f64) -> String {
    match s(a, "does") {
        "press" => tf(if at > 0.5 { "gpui.mgmt.live.pressed" } else { "gpui.mgmt.live.free" }, &[]),
        "throw" => tf(if at > 0.5 { "gpui.mgmt.live.thrown" } else { "gpui.mgmt.live.free" }, &[]),
        "plug" => tf(if at > 0.5 { "gpui.mgmt.live.plugged" } else { "gpui.mgmt.live.unplugged" }, &[]),
        _ => format!("{:.0} %", at * 100.0), // i18n-ok: a number
    }
}
/// The row under the 3D view: each part a hand can work, to be worked here too, and what the circuit does.
pub fn bar(m: &super::mgmt::Mgmt, light: bool, cx: &mut Context<Backplane>) -> Option<AnyElement> {
    let l = on(m)?;
    let c = |n: &str| theme::color(light, n);
    let tall = crate::scale::tpx(24.);
    let close = crate::ui::with_rect(div().id("live-close"), || "live:close".to_string()).flex_shrink_0().px_2().h(tall).flex().items_center().border_1().border_color(c("line")).cursor_pointer().hover(|d| d.bg(c("raise"))).child(trs("Close"))
        .on_click(cx.listener(|app, _, _, cx| { stop(app); app.ui_epoch += 1; cx.notify() }));
    let mut parts = div().w_full().flex().flex_wrap().gap_2();
    for (n, a) in l.acts.iter().enumerate() {
        let (r, at) = (s(a, "ref").to_string(), l.at[n]);
        let id = format!("live:{r}");
        let lit = at > 0.5 && s(a, "does") != "turn" || l.held.is_some_and(|h| h.0 == n);
        let step = |id: &str, by: f64, cx: &mut Context<Backplane>| { let id = id.to_string(); let shown = if by < 0.0 { "−" } else { "+" };
            crate::ui::with_rect(div().id(SharedString::from(id.clone())), move || id.clone()).h(tall).px_2().flex().items_center().cursor_pointer().hover(|d| d.bg(c("line"))).child(shown)
                .on_click(cx.listener(move |app, _, _, cx| { if let Some(at) = on(&app.screens.mgmt).and_then(|l| l.at.get(n).copied()) { put(app, n, (at + by).clamp(0.0, 1.0)) } app.ui_epoch += 1; cx.notify() })) };
        let turns = s(a, "does") == "turn";
        let (less, more) = (turns.then(|| step(&format!("{id}:less"), -0.1, cx)), turns.then(|| step(&format!("{id}:more"), 0.1, cx)));
        let words = crate::ui::with_rect(div().id(SharedString::from(id.clone())), move || id.clone()).h(tall).px_2().flex().items_center().gap_2().child(div().font_weight(FontWeight::BOLD).child(r)).child(div().text_color(c(if lit { "on-accent" } else { "dim" })).child(stands(a, at)))
            .when(!turns, |d| d.cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |app, _, _, cx| hand(app, Some(n), Hand::Down, cx)))
                .on_mouse_up(MouseButton::Left, cx.listener(|app, _, _, cx| hand(app, None, Hand::Up, cx)))
                .on_mouse_up_out(MouseButton::Left, cx.listener(|app, _, _, cx| hand(app, None, Hand::Up, cx))));
        parts = parts.child(div().flex().items_center().border_1().border_color(c(if lit { "accent" } else { "line" })).when(lit, |d| d.bg(c("accent")).text_color(c("on-accent"))).children(less).child(words).children(more));
    }
    // what lights, how much and by what current; then the volts of the nets
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let mut told: Vec<String> = l.now["lights"].as_object().into_iter().flatten().filter(|(r, _)| l.now["lamps"].as_array().into_iter().flatten().any(|x| x == r.as_str())).map(|(r, v)| format!("{r}: {} · {:.0} %", super::mgmt_power::unit(seen(num(&l.now["parts"][r])), "A"), num(v) * 100.0)).collect(); // i18n-ok: a name and its numbers
    // (what is past a limit first, as the hub marks it: the room is short)
    let mut said: Vec<(bool, String)> = l.now["answers"].as_object().into_iter().flatten().map(|(r, a)| (num(&l.now["lights"][r]) > -1.5, answer(r, a))).collect();
    said.sort_by_key(|s| s.0);
    told.extend(said.into_iter().map(|s| s.1));
    told.extend(l.now["nets"].as_object().into_iter().flatten().filter(|(_, v)| num(v).abs() > 1e-3).map(|(n, v)| format!("{n}: {}", super::mgmt_power::unit((num(v) * 1e3).round() / 1e3, "V")))); // i18n-ok: a net and its volts
    let slow = l.now["pace"].as_f64().filter(|p| *p > 0.0 && *p < 0.8);
    let title = if l.picture.is_none() { tf("gpui.mgmt.live.starting", &[]) } else { tf("gpui.mgmt.live.title", &[]) };
    Some(crate::ui::with_rect(div().id("live"), || "live".to_string()).w_full().flex_none().p_2().flex().flex_col().gap_1().bg(c("panel")).border_1().border_color(c("line")).text_size(crate::scale::tpx(12.)).text_color(c("text"))
        .child(div().w_full().flex().items_center().gap_2().child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(crate::scale::tpx(14.)).font_weight(FontWeight::BOLD).child(title)).child(close))
        .child(parts)
        // (one height, whatever it says: SexyRendr's window above it must not change its size with the words)
        .child(div().h(crate::scale::tpx(18.) * 5.).line_height(crate::scale::tpx(18.)).overflow_hidden().flex().flex_wrap().gap_x_4().children(told.into_iter().map(|t| div().flex_shrink_0().whitespace_nowrap().child(t))))
        .child(div().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(match slow { Some(p) => tf("gpui.mgmt.live.slow", &[("n", format!("{:.0}", p * 100.0).into())]), None => tf("gpui.mgmt.live.note", &[]) }))
        .into_any_element())
}

#[cfg(test)]
mod tests {
    use super::{given, sounds, goes, Hand, Instant, Live};
    use serde_json::json;
    #[test] fn live_a_button_springs_back_a_switch_stays_and_a_knob_turns() {
        assert_eq!((goes("press", 0.0, Hand::Down), goes("press", 0.0, Hand::Up)), (Some(1.0), Some(0.0)));
        assert_eq!((goes("throw", 1.0, Hand::Down), goes("throw", 1.0, Hand::Up)), (Some(0.0), None));
        assert_eq!((goes("turn", 0.5, Hand::Down), goes("turn", 0.5, Hand::Moved(0.25)), goes("turn", 0.5, Hand::Moved(-2.0))), (None, Some(0.75), Some(0.0)));
        assert_eq!(goes("plug", 1.0, Hand::Down), Some(0.0));
    }
    #[test] fn live_a_sounder_is_heard_while_it_sounds() {
        assert_eq!(sounds(&json!({"answers": {"BZ1": {"is": "tone", "at": 2300.0}, "K1": {"is": "arm", "at": 1.0}}})), Some(2300));
        assert_eq!((sounds(&json!({"answers": {"BZ1": {"is": "tone", "at": 0.0}}})), sounds(&json!({}))), (None, None));
    }
    #[test] fn live_where_a_piece_stands_goes_to_the_renderer() {
        let l = Live { case: "a".into(), project: String::new(), turn: 1, picture: None, acts: vec![json!({"ref": "SW1", "does": "press", "down_mm": 0.25}), json!({"ref": "RV1", "does": "turn", "turn_deg": 280.0})], at: vec![1.0, 1.0], now: json!({"nets": {"A": 1.0}, "lights": {}, "screens": {"DS1": {"dots": "", "level": 1.0}}}), seq: 1, held: None, drawn: Instant::now() };
        assert_eq!(given(&l), ["pose SW1 0.25 0", "pose RV1 0 140", "now {\"nets\":{\"A\":1.0},\"lights\":{},\"screens\":{\"DS1\":{\"dots\":\"\",\"level\":1.0}}}"]);
    }
}
