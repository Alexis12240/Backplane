//! The Power panel (screens/mgmt.rs hosts it; the hub's kicad/powerpanel.rs publishes `mgmt.power.<digest>`): a row for each net asked about
//! with `kicad_copper`, in the hub's order: the volts lost at its worst load, the watts lost in its copper, and how much of its limit the most
//! loaded track or via carries. A press selects the net in the open KiCad, lights it in the viewers and opens its loads under it. "Ask the
//! agent" sends the hub's request to fill the panel in. Under the nets, the parts asked about with `kicad_heat`: the watts each turns into heat
//! and its estimated temperature, or which number is missing. "Compare" lists the board's commits; with one picked, each net says under itself
//! what changed since it, for the same loads. Pure rules first (units), tested.
use crate::{hub::Command, i18n::{tf, trs}, screens::settings::Secret, theme, Backplane};
use gpui::{prelude::*, *};
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
/// Three significant digits, without an exponent or trailing zeros: 0.0123, 4.5, 120.
pub fn three(v: f64) -> String {
    if v == 0.0 || !v.is_finite() { return "0".into() }
    let places = (2 - v.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let t = format!("{v:.places$}");
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}
/// A value in its unit or, under one, in thousandths: "1.2 V", "35 mV", "250 mA".
pub fn unit(v: f64, u: &str) -> String { if v.abs() < 1.0 && v != 0.0 { format!("{} m{u}", three(v * 1000.0)) } else { format!("{} {u}", three(v)) } }
/// The share of the limit, whole percents; under one, "<1%".
pub fn percent(load: f64) -> String { if load > 0.0 && load < 0.01 { "<1%".into() } else { format!("{:.0}%", load * 100.0) } }
/// A row's three numbers (volts lost, watts, share of the limit); None when the hub has none for it.
pub fn numbers(r: &Value) -> Option<[String; 3]> {
    if r["status"] != "computed" { return None }
    Some([unit(r["drop_mv"].as_f64()? / 1000.0, "V"), unit(r["loss_w"].as_f64()?, "W"), percent(r["load"].as_f64()?)])
}
/// A value that moves from frame to frame, by three digits; what is nothing beside a millionth is nothing.
pub fn rounded(v: f64) -> f64 { if v.abs() < 1e-6 { 0.0 } else { v } }
/// The first names of a list, and how many more.
pub fn few(of: &[String]) -> String { let more = of.len().saturating_sub(5); format!("{}{}", of.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if more > 0 { format!(" +{more}") } else { String::new() }) } // i18n-ok: names and a count
/// A difference with its sign, "=" for none: "+12 mV", "−3 mW".
fn signed(v: f64, words: impl Fn(f64) -> String) -> String { if v == 0.0 { "=".into() } else { format!("{}{}", if v > 0.0 { "+" } else { "−" }, words(v.abs())) } } // i18n-ok: a sign and a number
/// What changed in a row's volts, watts and share of the limit (in points); None when there is nothing to compare.
pub fn changes(r: &Value) -> Option<[String; 3]> {
    let c = &r["change"];
    Some([signed(c["drop_mv"].as_f64()? / 1000.0, |v| unit(v, "V")), signed(c["loss_w"].as_f64()?, |v| unit(v, "W")), signed(c["load"].as_f64()?, |v| format!("{}pp", three(v * 100.0)))]) // i18n-ok: a number and its unit
}

/// A part's estimate as shown, whole degrees; None when the hub has none for it.
pub fn estimate(r: &Value) -> Option<String> { if r["status"] == "estimated" { r["junction_c"].as_f64().map(|c| format!("≈ {c:.0} °C")) } else { None } }

/// `of`: "net", "ref", "case" or "rev", what `name` names.
fn call(app: &mut Backplane, method: &str, of: &str, name: &str) {
    let p = json!({"project": app.screens.mgmt.project, of: name});
    eprintln!("GPUI_LOG {}", json!({"event": "power", "method": method, of: name}));
    let show = method == "mgmt.power.show";
    let _ = app.tx.try_send(Command::Rpc(method.into(), Secret(p), if show { "xsel" } else { "mgmt" }));
}
fn map_on(app: &Backplane, kind: &str) -> bool { app.screens.mgmt.power_map.want.as_ref().is_some_and(|w| w.kind == kind) }
/// A row pressed: its net or part selected in KiCad and lit in the viewers (zoomed on there, with no editor in the pane), what it holds shown;
/// pressed again, it folds away.
pub fn select(app: &mut Backplane, of: &'static str, name: &str, cx: &mut Context<Backplane>) {
    let sel = Some((of, name.to_string()));
    if app.screens.mgmt.power_sel == sel { app.screens.mgmt.power_sel = None; app.screens.mgmt.power_map = Default::default(); app.ui_epoch += 1; cx.notify(); return }
    app.screens.mgmt.power_sel = sel;
    if app.screens.mgmt.power_map.want.as_ref().is_some_and(|w| !w.case.is_empty()) { app.screens.mgmt.power_map = Default::default(); }
    // the board's temperature stays while its parts are looked at
    if of == "net" || !map_on(app, "temperature") { app.screens.mgmt.power_map = Default::default(); }
    call(app, "mgmt.power.show", of, name);
    if app.screens.kicad.is_none() { app.screens.xprobe.zoom = Some((String::new(), std::time::Instant::now())); }
    app.ui_epoch += 1; cx.notify();
}
/// A case pressed: it is painted over the board, by the same map as the case before it; pressed again, it goes.
fn select_case(app: &mut Backplane, name: &str, cx: &mut Context<Backplane>) {
    super::mgmt_live::stop(app);
    let sel = Some(("case", name.to_string()));
    let kind = app.screens.mgmt.power_map.want.as_ref().filter(|w| !w.case.is_empty()).map_or("voltage".to_string(), |w| w.kind.clone());
    app.screens.mgmt.power_steps = None;
    if app.screens.mgmt.power_sel == sel { app.screens.mgmt.power_sel = None; app.screens.mgmt.power_map = Default::default(); }
    else {
        app.screens.mgmt.power_sel = sel;
        if app.screens.mgmt.power_map.want.as_ref().is_none_or(|w| w.case != name) { super::netmap::toggle(app, "", name, &kind) }
        call(app, "mgmt.power.show", "case", name);
    }
    app.ui_epoch += 1; cx.notify();
}
/// What the panel offers first (the hub's `starts`), pressed: what it shows is shown, on a page that can draw it, or the agent is asked for it.
/// Pressed again, a map goes. One still being worked out is kept, and shown when it is ready (`start_next`).
fn start(app: &mut Backplane, id: &str, cx: &mut Context<Backplane>) {
    let d = app.screens.mgmt.data("power");
    let Some(st) = d["starts"].as_array().into_iter().flatten().find(|x| x["id"] == id).cloned() else { return };
    match s(&st, "state") { "ready" => {} "ask" => return ask(app, s(match s(&st, "ask") { "run" => return ask(app, s(&d["cases"], "ask_run").to_string(), cx), "live" => return ask(app, s(&d["cases"], "ask_live").to_string(), cx), "cases" => &d["cases"], "heat" => &d["heat"], _ => &d }, "ask").to_string(), cx), _ => {
        let next = if app.screens.mgmt.power_map.next == id { String::new() } else { id.to_string() };
        app.screens.mgmt.power_sel = None; app.screens.mgmt.power_map = Default::default(); app.screens.mgmt.power_map.next = next;
        app.ui_epoch += 1; cx.notify(); return
    } }
    let (case, net, kind) = (s(&st, "case"), s(&st, "net"), s(&st, "kind"));
    app.screens.mgmt.power_steps = None;
    if kind == "live" {
        let was = super::mgmt_live::on(&app.screens.mgmt).is_some_and(|l| l.case == case);
        app.screens.mgmt.power_sel = Some(("case", case.to_string())); app.screens.mgmt.power_map = Default::default(); app.screens.mgmt.power_film = None;
        if was { super::mgmt_live::stop(app) } else { super::mgmt_live::start(app, case) }
        app.ui_epoch += 1; cx.notify(); return
    }
    super::mgmt_live::stop(app); // one thing is shown at a time
    if kind == "run" {
        app.screens.mgmt.power_sel = Some(("case", case.to_string())); app.screens.mgmt.power_map = Default::default();
        if run_on(app, case).is_some() { app.screens.mgmt.power_film = None } else { run(app, case, "voltage") }
    } else if kind == "film" {
        // it plays on the 3D page, where a flat map would only be a light left on in this list
        let playing = film_on(app) && shows(&app.data["thread"]["viewer"], &["3d", "split"]);
        app.screens.mgmt.power_sel = None; app.screens.mgmt.power_map = Default::default();
        if playing { app.screens.mgmt.power_film = None } else { film(app, "") }
    } else if start_on(&st, app.screens.mgmt.power_map.want.as_ref()) { app.screens.mgmt.power_sel = None; app.screens.mgmt.power_map = Default::default() }
    else {
        // KiCad's own window draws no map: Backplane's view takes its place, as for the 3D page
        app.studio_leave_editor(cx);
        if !draws(&app.data["thread"]["viewer"], !case.is_empty(), kind != "temperature" && app.screens.studio.draws()) { app.rail_press("view-kind", "board", cx) }
        let of = if !case.is_empty() { Some(("case", case)) } else if !net.is_empty() { Some(("net", net)) } else { None };
        app.screens.mgmt.power_sel = of.map(|(k, n)| (k, n.to_string()));
        if app.screens.mgmt.power_map.want.as_ref().is_none_or(|w| w.case != case || w.net != net || w.kind != kind) { super::netmap::toggle(app, net, case, kind) }
        if let Some((k, n)) = of { call(app, "mgmt.power.show", k, n) }
    }
    app.ui_epoch += 1; cx.notify();
}
/// What becomes of an entry kept while the hub works it out: `None` still waits, `Some(true)` is shown now, `Some(false)` came to nothing.
fn start_ready(d: &Value, id: &str) -> Option<bool> {
    if d.is_null() { return None }
    match d["starts"].as_array().into_iter().flatten().find(|x| x["id"] == id).map(|x| s(x, "state")) { Some("working") => None, Some("ready") => Some(true), _ => Some(false) }
}
/// Called as the panel is drawn: the entry pressed too early is shown as soon as there is something to show.
pub(super) fn start_next(app: &mut Backplane, cx: &mut Context<Backplane>) {
    if app.screens.mgmt.power_map.next.is_empty() { return }
    let Some(show) = start_ready(&app.screens.mgmt.data("power"), &app.screens.mgmt.power_map.next) else { return };
    let id = std::mem::take(&mut app.screens.mgmt.power_map.next);
    // (after this frame: it can change the page that is being drawn)
    if show { cx.spawn(async move |this, cx| { let _ = this.update(cx, |this, cx| start(this, &id, cx)); }).detach() }
}
/// Whether the map on is the one this entry shows.
fn start_on(st: &Value, on: Option<&super::netmap::Want>) -> bool { on.is_some_and(|w| w.case == s(st, "case") && w.net == s(st, "net") && w.kind == s(st, "kind")) }
/// Whether a page on show draws a map: the board, for a whole circuit (`case`) the schematic too, and the 3D page while SexyRendr draws it (`solid`).
fn draws(viewer: &Value, case: bool, solid: bool) -> bool {
    shows(viewer, &["board", "split"]) || case && shows(viewer, &["schematic"]) || solid && shows(viewer, &["3d"])
}
/// Whether the film is what this list has on: a map asked for since takes the light.
fn film_on(app: &Backplane) -> bool { app.screens.mgmt.film().is_some_and(|f| f.case.is_empty()) && app.screens.mgmt.power_map.want.is_none() }
/// The map a run of this case is played by, when it is on or on its way.
fn run_on<'a>(app: &'a Backplane, case: &str) -> Option<&'a str> { let m = &app.screens.mgmt; m.power_film.as_ref().filter(|f| f.3 == case && !m.power_run.is_empty()).map(|_| m.power_run.as_str()) }
/// Whether one of these pages is on show.
fn shows(viewer: &Value, kinds: &[&str]) -> bool {
    let kind = |k: &str| kinds.contains(&k);
    if crate::screens::viewer::is_tiled(viewer) { viewer["tiles"].as_object().is_some_and(|t| t.values().any(|r| kind(s(r, "kind")))) } else { kind(s(viewer, "open")) }
}
/// An entry's icon, its words, and what it says of itself.
fn start_words(st: &Value, busy: bool) -> (&'static str, String, String) {
    let (icon, title) = match s(st, "id") { "live" => ("circle-play", "gpui.mgmt.start.live"), "run" => ("play", "gpui.mgmt.start.run"), "fault" => ("circle-alert", "gpui.mgmt.start.fault"), "voltage" => ("zap", "gpui.mgmt.start.voltage"), "current" => ("gauge", "gpui.mgmt.start.current"), "heat" => ("sun", "gpui.mgmt.start.heat"), _ => ("play", "gpui.mgmt.thermal.film") };
    let past = st["past"].as_u64().unwrap_or(0);
    let under = if busy || s(st, "state") == "working" { tf("gpui.mgmt.thermal.film.working", &[]) }
        else if s(st, "state") != "ready" { tf("gpui.mgmt.start.ask", &[]) }
        else if past > 0 { format!("{}: {}", s(st, "case"), tf("gpui.mgmt.cases.past", &[("n", past.into())])) } // i18n-ok: a case's name and the catalog's words
        else if s(st, "kind") == "film" { tf("gpui.mgmt.start.film.how", &[]) }
        else if s(st, "kind") == "live" { let of: Vec<&str> = st["acts"].as_array().into_iter().flatten().map(|a| s(a, "ref")).collect(); tf("gpui.mgmt.start.live.how", &[("parts", of.join(", ").into())]) }
        else if s(st, "kind") == "run" { tf("gpui.mgmt.start.run.how", &[("case", s(st, "case").to_string().into())]) }
        else if s(st, "kind") == "temperature" {
            let p = &st["part"];
            if p.is_object() { tf("gpui.mgmt.thermal.part", &[("ref", s(p, "ref").to_string().into()), ("c", format!("{:.0}", p["celsius"].as_f64().unwrap_or(0.0)).into())]) } else { format!("≈ {:.0} °C", st["c"].as_f64().unwrap_or(0.0)) }
        } else { format!("{}{}", s(st, "case"), s(st, "net")) };
    (icon, tf(title, &[]), under)
}
/// What there is to see, at the head of the panel.
fn starts(mut list: Stateful<Div>, d: &Value, on: Option<&super::netmap::Want>, next: &str, film: bool, asked: bool, light: bool, cx: &mut Context<Backplane>) -> Stateful<Div> {
    let c = |n: &str| theme::color(light, n);
    let rows: Vec<Value> = d["starts"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() { return list }
    list = list.child(div().flex_shrink_0().px_2().pt_2().pb_1().text_color(c("text")).child(tf("gpui.mgmt.start.title", &[])));
    let mut col = div().flex_shrink_0().flex().flex_col().gap_1().px_2().pb_2().border_b_1().border_color(c("rule"));
    for st in &rows {
        let id = s(st, "id").to_string();
        let (lit, ready) = (start_on(st, on) || film && id == "film" || next == id, s(st, "state") == "ready");
        let (icon, title, under) = start_words(st, asked && id == "film");
        let tone = if !ready { "faint" } else { match s(st, "tone") { "bad" => "bad", "warn" => "warn", _ => "dim" } };
        col = col.child(crate::ui::with_rect(div().id(SharedString::from(format!("power-start-{id}"))), { let id = id.clone(); move || format!("mgmt:start:{id}") })
            .flex_shrink_0().flex().items_center().gap_2().px_2().min_h(crate::scale::tpx(38.)).border_1().border_color(c(if lit { "accent" } else { "line" })).bg(c(if lit { "raise" } else { "panel" })).cursor_pointer().hover(|x| x.bg(c("raise")))
            .child(crate::art::icon(icon, 16., c(if lit { "accent" } else if ready { "text" } else { "faint" })))
            .child(div().flex_1().min_w_0().flex().flex_col().child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(c("text")).child(title))
                .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(crate::scale::tpx(11.)).text_color(c(tone)).child(under)))
            .on_click(cx.listener(move |this, _, _, cx| start(this, &id, cx))));
    }
    list.child(col)
}
/// What to improve, the worst first: what is wrong, what to do, and by which source. A press shows where; the button asks the agent to do it.
fn advice(mut list: Stateful<Div>, d: &Value, light: bool, cx: &mut Context<Backplane>) -> Stateful<Div> {
    let (c, a) = (|n: &str| theme::color(light, n), &d["advice"]);
    if !a.is_object() { return list }
    let rows: Vec<Value> = a["rows"].as_array().cloned().unwrap_or_default();
    let mut col = div().flex_shrink_0().flex().flex_col().gap_1().px_2().pt_2().pb_2().border_b_1().border_color(c("rule")).child(div().text_color(c("text")).child(tf("gpui.mgmt.advice.title", &[])));
    if rows.is_empty() { return list.child(col.child(div().text_size(crate::scale::tpx(11.)).text_color(c("faint")).child(tf(if a["working"] == true { "gpui.mgmt.advice.working" } else { "gpui.mgmt.advice.none" }, &[])))) }
    for r in &rows {
        let id = s(r, "id").to_string();
        let words = div().flex_1().min_w_0().flex().flex_col().gap(px(1.))
            .child(div().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(crate::i18n::tr(s(r, "say")).into_owned()))
            .child(div().text_color(c("text")).child(crate::i18n::tr(s(r, "do")).into_owned()))
            .child(div().text_size(crate::scale::tpx(10.)).text_color(c("faint")).child(crate::i18n::tr(s(r, "source")).into_owned()));
        col = col.child(crate::ui::with_rect(div().id(SharedString::from(format!("power-advice-{id}"))), { let id = id.clone(); move || format!("mgmt:advice:{id}") })
            .flex_shrink_0().flex().items_start().gap_2().px_2().py_1().border_1().border_color(c("line")).bg(c("panel")).cursor_pointer().hover(|x| x.bg(c("raise")))
            .child(div().pt(px(2.)).child(crate::art::icon("circle-alert", 14., c(if s(r, "tone") == "bad" { "bad" } else { "warn" }))))
            .child(words)
            .child(btn(cx, light, format!("mgmt:advice:ask:{id}"), tf("gpui.mgmt.power.ask", &[]), false, format!("adviceask:{id}")))
            .on_click(cx.listener(move |this, _, _, cx| advice_show(this, &id, cx))));
    }
    if let Some(n) = a["more"].as_u64().filter(|n| *n > 0) { col = col.child(div().text_size(crate::scale::tpx(11.)).text_color(c("faint")).child(tf("gpui.mgmt.advice.more", &[("n", n.into())]))) }
    list = list.child(col);
    list
}
fn advice_of(app: &Backplane, id: &str) -> Value { app.screens.mgmt.data("power")["advice"]["rows"].as_array().into_iter().flatten().find(|r| s(r, "id") == id).cloned().unwrap_or_default() }
/// Shows the part or the net that a piece of advice is of, on the page on show or else on the board.
fn advice_show(app: &mut Backplane, id: &str, cx: &mut Context<Backplane>) {
    let r = advice_of(app, id);
    let Some((of, name)) = ["ref", "net"].into_iter().map(|k| (k, s(&r, k).to_string())).find(|x| !x.1.is_empty()) else { return };
    app.studio_leave_editor(cx);
    if !shows(&app.data["thread"]["viewer"], &["board", "3d", "split", "schematic"]) { app.rail_press("view-kind", "board", cx) }
    call(app, "mgmt.power.show", of, &name);
    app.ui_epoch += 1; cx.notify();
}
/// One of the hub's requests (to fill the panel in, or to find a part's missing number), sent as the person's message in the pane's thread.
pub(super) fn ask(app: &mut Backplane, text: String, cx: &mut Context<Backplane>) {
    let tid = crate::screens::attach::raw_id(app.data["thread"]["id"].as_str().unwrap_or("")).to_string();
    if text.is_empty() || tid.is_empty() { return }
    let msg = format!("m{}-power", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    let _ = app.tx.try_send(Command::Rpc("turn.start".into(), Secret(json!({"thread": tid, "text": text, "msg": msg})), "mgmt"));
    app.ui_epoch += 1; cx.notify();
}
/// The e2e harness's controls: Ask, a row each, and the open row's Remove (and Ask, for a part with a number missing).
pub fn controls(m: &super::mgmt::Mgmt) -> Vec<(String, String, String)> {
    if m.peek()["open"] != "power" { return vec![] }
    let mut v: Vec<(String, String, String)> = vec![("mgmt:power:ask".into(), "Ask".into(), "power:ask".into()), ("mgmt:power:compare".into(), "Compare".into(), "power:compare".into())]; // i18n-ok: ctl ids
    if m.power_pick { for (i, x) in m.data("power")["versions"].as_array().into_iter().flatten().enumerate() { v.push((format!("mgmt:power:version:{i}"), s(x, "label").to_string(), format!("power:against:{}", s(x, "rev")))) } } // i18n-ok: ctl ids
    for r in m.data("power")["starts"].as_array().into_iter().flatten() { let id = s(r, "id"); v.push((format!("mgmt:start:{id}"), start_words(r, false).1, format!("power:start:{id}"))) }
    for r in m.data("power")["rows"].as_array().into_iter().flatten() {
        let n = s(r, "net");
        v.push((format!("mgmt:power:row:{n}"), n.to_string(), format!("power:row:{n}")));
        if !m.power_sel.as_ref().is_some_and(|x| x.0 == "net" && x.1 == n) { continue }
        if r["status"] == "computed" { for (kind, label) in MAPS { v.push((format!("mgmt:power:map:{kind}"), tf(label, &[]), format!("power:map:{kind}:{n}"))) } }
        v.push((format!("mgmt:power:forget:{n}"), "Remove".into(), format!("power:forget:{n}"))); // i18n-ok: ctl ids
    }
    let cases = &m.data("power")["cases"];
    if cases.is_object() { v.push(("mgmt:case:ask".into(), "Ask".into(), "power:caseask".into())) } // i18n-ok: ctl ids
    for r in cases["rows"].as_array().into_iter().flatten() {
        let n = s(r, "case");
        v.push((format!("mgmt:case:row:{n}"), n.to_string(), format!("power:case:{n}")));
        if !m.power_sel.as_ref().is_some_and(|x| x.0 == "case" && x.1 == n) { continue }
        for (kind, label) in MAPS { v.push((format!("mgmt:case:map:{kind}"), tf(label, &[]), format!("power:casemap:{kind}:{n}"))) }
        if has_steps(r) { v.push((format!("mgmt:case:steps:{n}"), tf("gpui.mgmt.step.show", &[]), format!("power:steps:{n}"))) }
        if r["run"].is_object() { for (kind, label) in MAPS { v.push((format!("mgmt:case:run:{kind}"), tf(label, &[]), format!("power:caserun:{kind}:{n}"))) } }
        if r["film"] == true { v.push((format!("mgmt:case:touch:{n}"), tf("gpui.mgmt.touch.show", &[]), format!("power:casemap:touch:{n}"))); v.push((format!("mgmt:case:film:{n}"), tf("gpui.mgmt.thermal.film", &[]), format!("power:casefilm:{n}"))) }
        v.push((format!("mgmt:case:forget:{n}"), "Remove".into(), format!("power:forgetcase:{n}"))); // i18n-ok: ctl ids
    }
    let heat = &m.data("power")["heat"];
    for r in m.data("power")["advice"]["rows"].as_array().into_iter().flatten() { let id = s(r, "id"); v.push((format!("mgmt:advice:{id}"), crate::i18n::tr(s(r, "do")).into_owned(), format!("power:advice:{id}"))); v.push((format!("mgmt:advice:ask:{id}"), tf("gpui.mgmt.power.ask", &[]), format!("power:adviceask:{id}"))) }
    if m.data("power")["thermal"]["status"] == "estimated" { v.push(("mgmt:power:map:temperature".into(), tf("gpui.mgmt.power.map.temperature", &[]), "power:map:temperature:".into())); v.push(("mgmt:power:film".into(), tf("gpui.mgmt.thermal.film", &[]), "power:film".into())) }
    if heat.is_object() { v.push(("mgmt:heat:ask".into(), "Ask".into(), "power:heatask".into())) } // i18n-ok: ctl ids
    for r in heat["rows"].as_array().into_iter().flatten() {
        let n = s(r, "ref");
        v.push((format!("mgmt:heat:row:{n}"), n.to_string(), format!("power:part:{n}")));
        if !m.power_sel.as_ref().is_some_and(|x| x.0 == "ref" && x.1 == n) { continue }
        v.push((format!("mgmt:heat:forget:{n}"), "Remove".into(), format!("power:forgetpart:{n}"))); // i18n-ok: ctl ids
        if !s(r, "ask").is_empty() { v.push((format!("mgmt:heat:find:{n}"), "Ask".into(), format!("power:find:{n}"))) } // i18n-ok: ctl ids
    }
    v
}
pub fn act(app: &mut Backplane, a: &str, cx: &mut Context<Backplane>) {
    let d = app.screens.mgmt.data("power");
    if a == "ask" { ask(app, s(&d, "ask").to_string(), cx) }
    else if let Some(id) = a.strip_prefix("start:") { start(app, id, cx) }
    else if let Some(id) = a.strip_prefix("advice:") { advice_show(app, id, cx) }
    else if let Some(id) = a.strip_prefix("adviceask:") { let r = advice_of(app, id); ask(app, s(&r, "ask").to_string(), cx) }
    else if a == "heatask" { ask(app, s(&d["heat"], "ask").to_string(), cx) }
    else if let Some(n) = a.strip_prefix("find:") { let text = d["heat"]["rows"].as_array().into_iter().flatten().find(|r| s(r, "ref") == n).map(|r| s(r, "ask").to_string()); ask(app, text.unwrap_or_default(), cx) }
    else if let Some(n) = a.strip_prefix("row:") { select(app, "net", n, cx) }
    else if let Some(n) = a.strip_prefix("part:") { select(app, "ref", n, cx) }
    else if let Some(n) = a.strip_prefix("forget:") { call(app, "mgmt.power.forget", "net", n); cx.notify() }
    else if let Some(n) = a.strip_prefix("forgetpart:") { call(app, "mgmt.power.forget", "ref", n); cx.notify() }
    else if a == "caseask" { ask(app, s(&d["cases"], "ask").to_string(), cx) }
    else if let Some(n) = a.strip_prefix("case:") { select_case(app, n, cx) }
    else if let Some(n) = a.strip_prefix("forgetcase:") { call(app, "mgmt.power.forget", "case", n); cx.notify() }
    else if let Some((kind, n)) = a.strip_prefix("casemap:").and_then(|x| x.split_once(':')) {
        app.screens.mgmt.power_steps = None; app.screens.mgmt.power_film = None;
        super::netmap::toggle(app, "", n, kind);
        // whether a hand can touch a part is painted on the parts themselves
        if kind == "touch" && app.screens.mgmt.power_map.want.is_some() { to_3d(app, cx) }
        app.ui_epoch += 1; cx.notify()
    }
    else if let Some((kind, n)) = a.strip_prefix("caserun:").and_then(|x| x.split_once(':')) {
        app.screens.mgmt.power_steps = None; app.screens.mgmt.power_map = Default::default();
        if run_on(app, n) == Some(kind) { app.screens.mgmt.power_film = None } else { run(app, n, kind) }
        app.ui_epoch += 1; cx.notify()
    }
    else if let Some(n) = a.strip_prefix("steps:") { if app.screens.mgmt.power_steps.as_ref().is_some_and(|x| x.case == n) { steps_end(app) } else { super::plotview::probe_part(app, ""); step_to(app, n, 0, true, cx) } app.ui_epoch += 1; cx.notify() }
    else if a == "compare" {
        app.screens.mgmt.power_pick ^= true;
        // the hub looks for new commits
        if app.screens.mgmt.power_pick { let _ = app.tx.try_send(Command::Rpc("mgmt.watch".into(), Secret(json!({"project": app.screens.mgmt.project})), "mgmt")); }
        app.ui_epoch += 1; cx.notify()
    }
    else if let Some(rev) = a.strip_prefix("against:") { app.screens.mgmt.power_pick = false; call(app, "mgmt.power.compare", "rev", rev); app.ui_epoch += 1; cx.notify() }
    else if let Some(n) = a.strip_prefix("casefilm:") { app.screens.mgmt.power_steps = None; if case_film(app) == Some(n) { app.screens.mgmt.power_film = None } else { app.screens.mgmt.power_map = Default::default(); film(app, n) } app.ui_epoch += 1; cx.notify() }
    else if a == "film" { film(app, ""); app.ui_epoch += 1; cx.notify() }
    else if let Some((kind, n)) = a.strip_prefix("map:").and_then(|x| x.split_once(':')) { super::netmap::toggle(app, n, "", kind); app.ui_epoch += 1; cx.notify() }
}
/// The simulated case whose film is on or on its way.
fn case_film(app: &Backplane) -> Option<&str> { if !app.screens.mgmt.power_run.is_empty() { return None } app.screens.mgmt.power_film.as_ref().map(|f| f.3.as_str()).filter(|c| !c.is_empty()) }
/// How the board warms, or how it does in a simulated case, asked of the hub; it is played on the 3D page when it comes.
fn film(app: &mut Backplane, case: &str) { app.screens.mgmt.power_map.next.clear(); film_on_top(app, case) }
/// The same, over what is shown until it comes.
fn film_on_top(app: &mut Backplane, case: &str) {
    film_asked(app, case);
    let _ = app.tx.try_send(Command::Rpc("mgmt.power.film".into(), Secret(json!({"project": app.screens.mgmt.project, "case": case})), "power-film"));
}
/// What a film is of, by the panel's data: a run (`runs`), of its case on this board; one of the heat, of the temperature that is out. The temperature is
/// worked out anew when the 3D view has read a part's model, which does not make a run another.
fn film_of(d: &Value, case: &str, runs: bool) -> Value {
    if runs { d["cases"]["rows"].as_array().into_iter().flatten().find(|r| r["case"] == case).map(|r| r["run"]["of"].clone()).unwrap_or_default() } else { d["thermal"]["id"].clone() }
}
fn film_asked(app: &mut Backplane, case: &str) {
    app.screens.mgmt.power_run.clear();
    app.screens.mgmt.power_film = Some((vec![film_of(&app.screens.mgmt.data("power"), case, false)], app.screens.mgmt.project.clone(), None, case.into()));
}
/// A case that ran over time, played on the board; asked of the hub, and shown when it comes.
fn run(app: &mut Backplane, case: &str, kind: &str) {
    film_asked(app, case); // (the same way in, and the same way out)
    let of = film_of(&app.screens.mgmt.data("power"), case, true);
    if let Some(f) = &mut app.screens.mgmt.power_film { f.0 = vec![of] }
    app.screens.mgmt.power_run = kind.into();
    let _ = app.tx.try_send(Command::Rpc("mgmt.power.run".into(), Secret(json!({"project": app.screens.mgmt.project, "case": case, "kind": kind})), "power-film"));
}
pub(super) fn to_3d(app: &mut Backplane, cx: &mut Context<Backplane>) {
    app.studio_leave_editor(cx);
    if !shows(&app.data["thread"]["viewer"], &["3d", "split"]) { app.rail_press("view-kind", "3d", cx) }
}

// ---- a fault, a step at a time

/// Where a fault's telling is (`steps` of the case's row, decided by the hub). `auto`: it goes on by itself; `turn`: which telling this is, a newer
/// one ends the last's timer.
pub struct Steps { pub case: String, pub at: usize, pub auto: bool, turn: u64 }
/// How long a step stands before the next, s; one that warms, once its film has played.
const STANDS: f32 = 6.0;
fn has_steps(r: &Value) -> bool { r["steps"].as_array().is_some_and(|x| !x.is_empty()) }
fn steps_of(m: &super::mgmt::Mgmt, case: &str) -> Vec<Value> { m.data("power")["cases"]["rows"].as_array().into_iter().flatten().find(|r| r["case"] == case).and_then(|r| r["steps"].as_array().cloned()).unwrap_or_default() }
fn steps_end(app: &mut Backplane) { app.screens.mgmt.power_steps = None; app.screens.mgmt.power_film = None; app.screens.mgmt.power_map = Default::default(); }
fn step_to(app: &mut Backplane, case: &str, at: usize, auto: bool, cx: &mut Context<Backplane>) {
    let all = steps_of(&app.screens.mgmt, case);
    let Some(step) = all.get(at) else { return steps_end(app) };
    let turn = app.screens.mgmt.power_steps.as_ref().map_or(0, |x| x.turn) + 1;
    app.screens.mgmt.power_steps = Some(Steps { case: case.into(), at, auto: auto && at + 1 < all.len(), turn });
    let (of, kind) = (s(step, "case").to_string(), s(step, "kind").to_string());
    if kind == "film" { film_on_top(app, &of) } else {
        // what is shown stays until the next is here
        if app.screens.mgmt.power_film.as_ref().is_some_and(|f| f.2.is_none()) { app.screens.mgmt.power_film = None }
        if app.screens.mgmt.power_map.want.as_ref().is_none_or(|w| w.case != of || w.kind != kind) { super::netmap::toggle(app, "", &of, &kind) }
    }
    to_3d(app, cx);
    if app.screens.mgmt.power_steps.as_ref().is_some_and(|x| x.auto) { step_timer(turn, cx) }
}
/// Counts from when the step is on show, not from when it was asked for.
fn step_timer(turn: u64, cx: &mut Context<Backplane>) {
    cx.spawn(async move |weak, cx| {
        let mut since: Option<std::time::Instant> = None;
        loop {
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            let on = weak.update(cx, |app, cx| {
                let m = &app.screens.mgmt;
                let Some((case, at)) = m.power_steps.as_ref().filter(|x| x.turn == turn && x.auto).map(|x| (x.case.clone(), x.at)) else { return false };
                let film = steps_of(m, &case).get(at).is_some_and(|x| x["kind"] == "film");
                let here = if film { m.film().is_some() } else { m.power_map.here() };
                if !here || !app.screens.studio.draws() { since = None; return true }
                let stands = if film { crate::viewers::heatfilm::PLAYS + 3.0 } else { STANDS };
                if since.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32() < stands { return true }
                step_to(app, &case, at + 1, true, cx); app.ui_epoch += 1; cx.notify();
                false
            });
            if !on.unwrap_or(false) { return }
        }
    }).detach();
}
/// A step in words: its title, and what stands beside it, each with whether it is past a limit.
fn step_words(step: &Value, fault: &str) -> (String, Vec<(String, bool)>) {
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let id = s(step, "id");
    let title = match id { "before" => tf("gpui.mgmt.step.before", &[]), "fault" => tf("gpui.mgmt.step.fault", &[("what", fault.to_string().into())]), "current" => tf("gpui.mgmt.step.current", &[]), "past" => tf("gpui.mgmt.step.past", &[]), "heat" => tf("gpui.mgmt.step.heat", &[]), _ => tf("gpui.mgmt.touch.title", &[]) };
    let mut said: Vec<(String, bool)> = step["told"].as_array().into_iter().flatten().map(|t| {
        let (u, v) = (s(t, "unit"), num(&t["value"]));
        if t["over"] == true {
            let what = if t["copper"].is_string() { trs(s(t, "copper")) } else { s(t, "what").to_string() };
            let least = t["least"].as_f64().filter(|m| v < *m);
            return (tf(if least.is_some() { "gpui.mgmt.cases.limit.least" } else { "gpui.mgmt.cases.limit.most" }, &[("what", what.into()), ("value", unit(v, u).into()), ("limit", unit(least.unwrap_or(num(&t["most"])), u).into())]), true)
        }
        (match t["was"].as_f64() { Some(w) => format!("{}: {} → {}", s(t, "what"), unit(w, u), unit(v, u)), None => format!("{}: {}", s(t, "what"), unit(v, u)) }, false) // i18n-ok: a name and its values
    }).collect();
    if said.is_empty() { match id { "past" => said.push((tf("gpui.mgmt.step.none", &[]), false)), "fault" | "current" => said.push((tf("gpui.mgmt.step.same", &[]), false)), _ => {} } }
    (title, said)
}
/// The row under the 3D view while a fault is told: which step this is, what changes in it, and the way back and on.
pub fn steps_bar(m: &super::mgmt::Mgmt, light: bool, cx: &mut Context<Backplane>) -> Option<AnyElement> {
    let on = m.power_steps.as_ref()?;
    let all = steps_of(m, &on.case);
    let step = all.get(on.at)?;
    let c = |n: &str| theme::color(light, n);
    let fault: Vec<String> = m.data("power")["cases"]["rows"].as_array().into_iter().flatten().find(|r| r["case"] == on.case.as_str()).and_then(|r| r["fault"].as_array().cloned()).unwrap_or_default().iter().filter_map(|f| f.as_str().map(String::from)).collect();
    let (title, said) = step_words(step, &few(&fault));
    let (case, at, last, auto) = (on.case.clone(), on.at, all.len() - 1, on.auto);
    let press = |id: &'static str, label: String, on: bool, to: Option<(usize, bool)>, cx: &mut Context<Backplane>| {
        let case = case.clone();
        crate::ui::with_rect(div().id(id), move || id.to_string()).flex_shrink_0().px_2().h(crate::scale::tpx(24.)).flex().items_center().border_1().border_color(c(if on { "accent" } else { "line" })).cursor_pointer().hover(|d| d.bg(c("raise"))).child(label)
            .on_click(cx.listener(move |app, _, _, cx| { match to { Some((i, auto)) => step_to(app, &case, i, auto, cx), None => steps_end(app) } app.ui_epoch += 1; cx.notify() }))
    };
    let dots = div().flex().items_center().gap_1().children((0..=last).map(|i| {
        let case = case.clone();
        div().id(("step", i)).py_1().cursor_pointer().child(div().w(px(22.)).h(px(4.)).bg(c(if i == at { "accent" } else if i < at { "dim" } else { "line" })))
            .on_click(cx.listener(move |app, _, _, cx| { step_to(app, &case, i, false, cx); app.ui_epoch += 1; cx.notify() }))
    }));
    let tall = crate::scale::tpx(18.);
    let played = press("step:play", tf(if auto { "gpui.mgmt.thermal.film.pause" } else { "gpui.mgmt.thermal.film.play" }, &[]), auto, Some(if auto { (at, false) } else if at == last { (0, true) } else { (at, true) }), cx);
    let (back, next, close) = (press("step:back", tf("gpui.mgmt.step.back", &[]), false, Some((at.saturating_sub(1), false)), cx), press("step:next", tf("gpui.mgmt.step.next", &[]), false, Some((if at == last { 0 } else { at + 1 }, false)), cx), press("step:close", trs("Close"), false, None, cx));
    Some(crate::ui::with_rect(div().id("steps"), || "steps".to_string()).w_full().flex_none().p_2().flex().flex_col().gap_1().bg(c("panel")).border_1().border_color(c("line")).text_size(crate::scale::tpx(12.)).text_color(c("text"))
        .child(div().w_full().flex().items_center().gap_2()
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(crate::scale::tpx(14.)).font_weight(FontWeight::BOLD).child(format!("{}. {title}", at + 1))).child(dots).child(close)) // i18n-ok: a number and the step's title
        // (a row of one height: SexyRendr's window above it must not change its size with the words)
        .child(div().h(tall * 2.).line_height(tall).overflow_hidden().flex().flex_wrap().gap_x_4().children(said.into_iter().map(|(t, bad)| div().flex_shrink_0().whitespace_nowrap().when(bad, |d| d.text_color(c("bad")).font_weight(FontWeight::BOLD)).child(t))))
        .child(div().w_full().flex().items_center().gap_2().child(played).child(back).child(next)
            .child(div().flex_1().min_w_0().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(tf("gpui.mgmt.step.note", &[])))).into_any_element())
}
/// What a simulation on show says of a part that was clicked: each line's name and words, and whether it is past a limit.
pub fn of_part(m: &super::mgmt::Mgmt, part: &str) -> Vec<(String, String, bool)> {
    let film = m.film();
    let map = super::netmap::solid(m);
    let case = map.as_ref().map(|x| x.case.clone()).or(film.as_ref().map(|f| f.case.clone())).unwrap_or_default();
    if case.is_empty() || part.is_empty() { return vec![] }
    let d = m.data("power");
    let Some(r) = d["cases"]["rows"].as_array().into_iter().flatten().find(|r| r["case"] == case.as_str()) else { return vec![] };
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let mut out = vec![(tf("gpui.mgmt.part.case", &[]), case, false)];
    // of a circuit at work: the most it comes to, as the row's numbers are of one instant
    let most = film.as_ref().and_then(|f| f.run.as_ref()).and_then(|r| r.parts.get(part)).map(|v| v.iter().copied().fold(0.0, f64::max));
    if let Some(a) = most { out.push((tf("gpui.mgmt.cases.amps", &[]), tf("gpui.mgmt.part.upto", &[("v", unit(a, "A").into())]), false)) }
    else { match r["parts"].as_array().into_iter().flatten().find(|p| p["ref"] == part) {
        Some(p) => for (key, now, was, u) in [("gpui.mgmt.cases.amps", "amps", "was_amps", "A"), ("gpui.mgmt.cases.watts", "watts", "was_watts", "W")] {
            let text = match p[was].as_f64() { Some(w) if w != num(&p[now]) => format!("{} → {}", unit(w, u), unit(num(&p[now]), u)), _ => unit(num(&p[now]), u) };
            out.push((tf(key, &[]), text, false));
        },
        None => out.push((tf("gpui.mgmt.cases.amps", &[]), tf("gpui.mgmt.part.none", &[]), false)),
    } }
    for l in r["limits"].as_array().into_iter().flatten().filter(|l| l["what"] == part) {
        let (v, u) = (num(&l["value"]), s(l, "unit"));
        let limit = l["least"].as_f64().filter(|m| v < *m || l["most"].is_null()).unwrap_or(num(&l["most"]));
        out.push((tf("gpui.mgmt.part.limit", &[]), format!("{} / {}", unit(v, u), unit(limit, u)), l["over"] == true));
    }
    if r["fault"].as_array().is_some_and(|f| f.iter().any(|f| f == part)) { out.push((tf("gpui.mgmt.part.fault", &[]), tf("gpui.mgmt.part.fault.yes", &[]), true)) }
    if let Some((c, more)) = film.as_ref().filter(|f| f.run.is_none()).and_then(|f| f.settled(part)) { out.push((tf("gpui.mgmt.part.settles", &[]), format!("{} {c:.0} °C", if more { ">" } else { "≈" }), false)) } // i18n-ok: a value with its unit
    if let Some(h) = map.as_ref().and_then(|x| x.hands.iter().find(|h| h.part == part)) {
        if let Some(c) = h.c { out.push((tf("gpui.mgmt.part.settles", &[]), format!("{} {c:.0} °C", if h.more { ">" } else { "≈" }), false)) } // i18n-ok: a value with its unit
        let key = match h.say.as_str() { "ok" => "gpui.mgmt.part.touch.ok", "near" => "gpui.mgmt.part.touch.near", "hot" => "gpui.mgmt.part.touch.hot", "volts" => "gpui.mgmt.part.touch.volts", _ => "gpui.mgmt.part.touch.unknown" };
        out.push((tf("gpui.mgmt.part.touch", &[]), tf(key, &[]), matches!(h.say.as_str(), "hot" | "volts")));
    }
    out
}
pub fn got_film(app: &mut Backplane, v: &Value, cx: &mut Context<Backplane>) {
    let film = if v["ok"] == true { crate::viewers::heatfilm::Film::read(&v["result"]).map(std::sync::Arc::new) } else { None };
    eprintln!("GPUI_LOG {}", json!({"event": "power_film", "ok": v["ok"], "read": film.is_some(), "error": v["error"]}));
    let (d, kind) = (app.screens.mgmt.data("power"), app.screens.mgmt.power_run.clone());
    let Some(want) = &mut app.screens.mgmt.power_film else { return };
    // (one asked for since is still to come)
    if film.as_ref().is_some_and(|f| f.case != want.3 || f.run.as_ref().map(|r| if r.volts { "voltage" } else { "current" }).unwrap_or("") != kind) { return }
    // asking can work the temperature out anew, and the film may come before that does
    want.0.push(v["result"]["of"].clone());
    if film.is_none() { app.screens.mgmt.power_film = None; app.screens.mgmt.error = crate::hub::rpc_error(v); return }
    if want.1 != app.screens.mgmt.project || !want.0.contains(&film_of(&d, &want.3, !kind.is_empty())) { app.screens.mgmt.power_film = None; return }
    want.2 = film;
    // it takes the place of the step before it
    if app.screens.mgmt.power_steps.is_some() { app.screens.mgmt.power_map = Default::default() }
    if !matches!(app.data["thread"]["viewer"]["open"].as_str(), Some("3d" | "split")) { app.rail_press("view-kind", "3d", cx) }
}
impl super::mgmt::Mgmt {
    /// The film to play on the 3D page: of the board the panels are of.
    pub fn film(&self) -> Option<std::sync::Arc<crate::viewers::heatfilm::Film>> { self.power_film.as_ref().filter(|f| f.1 == self.project)?.2.clone() }
}

/// The maps a net has: what the hub calls each, and its word.
const MAPS: [(&str, &str); 2] = [("voltage", "gpui.mgmt.power.map.voltage"), ("current", "gpui.mgmt.power.map.current")];

fn btn(cx: &mut Context<Backplane>, light: bool, id: String, label: String, on: bool, action: String) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    let rect = id.clone();
    crate::ui::with_rect(div().id(SharedString::from(id)), move || rect).flex_shrink_0().h(crate::scale::tpx(22.)).px_2().flex().items_center().text_size(crate::scale::tpx(11.)).cursor_pointer()
        .map(|d| if on { d.bg(c("accent")).text_color(c("on-accent")) } else { d.bg(c("raise")).hover(|s| s.bg(c("line"))) }).child(label).on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); act(this, &action, cx) })).into_any_element()
}
/// The numbers' columns, right-aligned: volts, watts, share of the limit.
fn column(i: usize) -> Div { div().w(crate::scale::tpx([66., 66., 44.][i])).flex_shrink_0().flex().justify_end().whitespace_nowrap() }

/// What a pressed row says under itself: its loads, the most loaded piece, what is over, why there is no number, what was assumed.
fn detail(r: &Value, map: Option<&str>, kicad: bool, light: bool, cx: &mut Context<Backplane>) -> Div {
    let c = |n: &str| theme::color(light, n);
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let mut d = div().flex_shrink_0().flex().flex_col().gap(px(2.)).pl(px(14.)).pr_2().py_1().bg(c("panel")).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().child(tf("gpui.mgmt.power.from", &[("source", s(r, "source").to_string().into()), ("amps", unit(num(&r["amps"]), "A").into())])));
    if !s(r, "reason").is_empty() { d = d.child(div().text_color(c(if r["status"] == "error" { "bad" } else { "text" })).child(trs(s(r, "reason")))) }
    for l in r["loads"].as_array().into_iter().flatten() {
        d = d.child(div().flex().items_center().gap_2().child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(c("text")).child(s(l, "pad").to_string()))
            .child(div().flex_shrink_0().child(unit(num(&l["amps"]), "A"))).children(l["was_mv"].as_f64().map(|v| div().flex_shrink_0().text_color(c("faint")).child(format!("{} →", unit(v / 1000.0, "V"))))) // i18n-ok: a number and its unit
            .child(column(0).text_color(c("text")).child(unit(num(&l["drop_mv"]) / 1000.0, "V"))));
    }
    let more = r["more_loads"].as_u64().unwrap_or(0);
    if more > 0 { d = d.child(div().child(tf("gpui.mgmt.power.moreloads", &[("n", more.into())]))) }
    let hot = &r["hot"];
    if hot.is_object() { d = d.child(div().child(tf("gpui.mgmt.power.hot", &[("c", three(num(&hot["copper_c"])).into()), ("drop", unit(num(&hot["drop_mv"]) / 1000.0, "V").into()), ("loss", unit(num(&hot["loss_w"]), "W").into())]))) }
    let m = &r["most_loaded"];
    if m.is_object() { d = d.child(div().child(tf("gpui.mgmt.power.most", &[("what", trs(s(m, "what")).into()), ("amps", unit(num(&m["amps"]), "A").into()), ("limit", unit(num(&m["limit_amps"]), "A").into())]))) }
    if let Some([drop, loss, load]) = numbers(&r["was"]) { d = d.child(div().child(tf("gpui.mgmt.power.compare.before", &[("drop", drop.into()), ("loss", loss.into()), ("load", load.into())]))) }
    else if !s(&r["was"], "reason").is_empty() { d = d.child(div().child(tf("gpui.mgmt.power.compare.reason", &[("reason", trs(s(&r["was"], "reason")).into())]))) }
    let over = r["over"].as_u64().unwrap_or(0);
    if over > 0 { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.power.over", &[("n", over.into())]))) }
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) { d = d.child(div().text_color(c("warn")).child(trs(w))) }
    let net = s(r, "net");
    if r["status"] == "computed" {
        d = d.child(div().flex().items_center().gap_1().child(div().flex_1().child(tf("gpui.mgmt.power.map", &[])))
            .children(MAPS.map(|(kind, label)| btn(cx, light, format!("mgmt:power:map:{kind}"), tf(label, &[]), map == Some(kind), format!("map:{kind}:{net}")))));
        if kicad && map.is_some() { d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.map.kicad", &[]))) }
    }
    d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.assumed", &[("c", three(num(&r["copper_c"])).into()), ("um", three(num(&r["plating_um"])).into())])))
        .child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:power:forget:{net}"), trs("Remove"), false, format!("forget:{net}"))))
}

/// The board's versions to compare with, newest first; the one in use, pressed again, stops the comparison.
fn versions(d: &Value, light: bool, cx: &mut Context<Backplane>) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    let used = s(&d["against"], "rev").to_string();
    let mut list = div().id("power-versions").flex_shrink_0().max_h(relative(0.4)).overflow_y_scroll().flex().flex_col().bg(c("panel")).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(12.));
    let item = |id: String, on: bool, label: String, day: String, rev: String| {
        let rect = id.clone();
        crate::ui::with_rect(div().id(SharedString::from(id)), move || rect.clone()).flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(24.)).cursor_pointer().when(on, |x| x.bg(c("raise"))).hover(|x| x.bg(c("raise")))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(label)).child(div().flex_shrink_0().text_color(c("dim")).child(day))
            .on_click(cx.listener(move |this, _, _, cx| act(this, &format!("against:{rev}"), cx))).into_any_element()
    };
    if !used.is_empty() { list = list.child(item("mgmt:power:stop".into(), false, tf("gpui.mgmt.power.compare.stop", &[]), String::new(), String::new())) }
    let all = d["versions"].as_array().cloned().unwrap_or_default();
    for (i, v) in all.iter().enumerate() {
        let (rev, on) = (s(v, "rev").to_string(), s(v, "rev") == used);
        list = list.child(item(format!("mgmt:power:version:{i}"), on, s(v, "label").to_string(), super::mgmt_life::day(v["at"].as_u64().unwrap_or(0)), if on { String::new() } else { rev }));
    }
    if all.is_empty() { list = list.child(div().px_2().py_2().text_color(c("faint")).child(tf("gpui.mgmt.power.compare.none", &[]))) }
    list.into_any_element()
}
/// Which version the rows are compared with, and how many nets got worse and better.
fn against(a: &Value, light: bool) -> Div {
    let c = |n: &str| theme::color(light, n);
    let n = |k: &str| a[k].as_u64().unwrap_or(0);
    div().flex_shrink_0().flex().items_center().gap_2().px_2().py_1().border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().child(tf("gpui.mgmt.power.compare.with", &[("label", s(a, "label").to_string().into()), ("day", super::mgmt_life::day(n("at")).into())])))
        .child(if a["error"].is_null() { div().flex_shrink_0().child(tf("gpui.mgmt.power.compare.tally", &[("worse", n("worse").into()), ("better", n("better").into())])) }
            else { div().text_color(c("bad")).child(tf("gpui.mgmt.power.compare.unread", &[])) })
}

/// The words for the numbers an estimate needs, by the hub's ids.
fn need(id: &str) -> String { match id { "ambient" => tf("gpui.mgmt.heat.need.ambient", &[]), "power" => tf("gpui.mgmt.heat.need.power", &[]), _ => tf("gpui.mgmt.heat.need.resistance", &[]) } }
/// What a pressed part says under itself: its three numbers with their sources (or that one is missing), its range, its limit, and what the
/// estimate leaves out.
fn heat_detail(r: &Value, light: bool, cx: &mut Context<Backplane>) -> Div {
    let c = |n: &str| theme::color(light, n);
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let part = s(r, "ref");
    let mut d = div().flex_shrink_0().flex().flex_col().gap(px(2.)).pl(px(14.)).pr_2().py_1().bg(c("panel")).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"));
    if !s(r, "reason").is_empty() { d = d.child(div().text_color(c("bad")).child(trs(s(r, "reason")))) } else {
        let given = [("ambient", r["ambient_c"].as_f64().map(|v| format!("{} °C", three(v))), None), ("power", r["watts"].as_f64().map(|v| unit(v, "W")), Some(s(r, "watts_from"))), ("resistance", r["rth_k_w"].as_f64().map(|v| format!("{} K/W", three(v))), Some(s(r, "rth_from")))];
        for (id, value, from) in given {
            let has = value.is_some();
            d = d.child(div().flex().items_center().gap_2().child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(need(id)))
                .child(div().flex_shrink_0().text_color(c(if has { "text" } else { "warn" })).child(value.unwrap_or_else(|| tf("gpui.mgmt.heat.gap", &[])))));
            if let (true, Some(f)) = (has, from) { d = d.child(div().text_color(c("faint")).child(if f.is_empty() { tf("gpui.mgmt.heat.nofrom", &[]) } else { f.to_string() })) }
        }
    }
    if r["status"] == "estimated" {
        let (t, k) = (&r["junction_range_c"], &r["rth_range"]);
        if t.is_array() { d = d.child(div().child(tf("gpui.mgmt.heat.range", &[("lo", format!("{:.0}", num(&t[0])).into()), ("hi", format!("{:.0}", num(&t[1])).into()), ("rlo", three(num(&k[0])).into()), ("rhi", three(num(&k[1])).into())]))) }
        let alone = &r["no_range"];
        if alone.is_object() { d = d.child(div().when(alone["over_limit"] == true, |d| d.text_color(c("warn"))).child(tf("gpui.mgmt.heat.norange", &[("rth", three(num(&alone["rth_k_w"])).into()), ("c", format!("{:.0}", num(&alone["junction_c"])).into())]))) }
        let limit = three(num(&r["limit_c"]));
        d = d.child(match s(r, "over_limit") {
            "yes" => div().text_color(c("warn")).child(tf("gpui.mgmt.heat.limit.yes", &[("limit", limit.into())])),
            "maybe" => div().text_color(c("warn")).child(tf("gpui.mgmt.heat.limit.maybe", &[("limit", limit.into())])),
            "no" => div().child(tf("gpui.mgmt.heat.limit.no", &[("margin", three(num(&r["limit_c"]) - num(&r["junction_c"])).into()), ("limit", limit.into())])),
            _ => div().child(tf("gpui.mgmt.heat.limit.unknown", &[])),
        }).child(div().text_color(c("faint")).child(tf("gpui.mgmt.heat.assumed", &[])));
    }
    let mut acts = div().flex().justify_end().gap_2();
    if !s(r, "ask").is_empty() { acts = acts.child(btn(cx, light, format!("mgmt:heat:find:{part}"), tf("gpui.mgmt.power.ask", &[]), false, format!("find:{part}"))) }
    d.child(acts.child(btn(cx, light, format!("mgmt:heat:forget:{part}"), trs("Remove"), false, format!("forgetpart:{part}"))))
}
/// A part past its limit in words: what it is over, what may happen, and to check its own limit when only its kind's is known.
fn risk(r: &Value) -> String {
    let of = [("ref", s(r, "ref").to_string().into()), ("t", format!("{:.0}", r["celsius"].as_f64().unwrap_or(0.0)).into()), ("c", format!("{:.0}", r["limit_c"].as_f64().unwrap_or(0.0)).into())];
    let typical = r["typical"] == true;
    let said = [tf(if typical { "gpui.mgmt.thermal.over.typical" } else { "gpui.mgmt.thermal.over" }, &of), crate::viewers::heatfilm::risk_of(s(r, "of")), if typical { tf("gpui.mgmt.thermal.check", &[]) } else { String::new() }];
    said.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ") // i18n-ok: sentences of the catalog
}
/// The whole board's estimated temperature, with its map: what it was worked out from, or what is missing.
fn thermal(list: Stateful<Div>, b: &Value, on: bool, asked: bool, kicad: bool, light: bool, cx: &mut Context<Backplane>) -> Stateful<Div> {
    let c = |n: &str| theme::color(light, n);
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf("gpui.mgmt.thermal.title", &[])));
    let mut d = div().flex_shrink_0().flex().flex_col().gap(px(2.)).px_2().py_1().border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"));
    match s(b, "status") {
        "estimated" => {
            top = top.child(btn(cx, light, "mgmt:power:film".into(), tf(if asked { "gpui.mgmt.thermal.film.working" } else { "gpui.mgmt.thermal.film" }, &[]), false, if asked { String::new() } else { "film".into() }));
            top = top.child(btn(cx, light, "mgmt:power:map:temperature".into(), tf("gpui.mgmt.power.map", &[]), on, "map:temperature:".into()));
            d = d.child(div().flex().items_center().gap_2().text_size(crate::scale::tpx(12.)).text_color(c("text")).child(div().flex_1().min_w_0().child(tf("gpui.mgmt.thermal.hottest", &[]))).child(format!("≈ {:.0} °C", num(&b["hottest_c"]))));
            if on && kicad { d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.map.kicad", &[]))) }
            if b["hottest_part"].is_object() { d = d.child(tf("gpui.mgmt.thermal.part", &[("ref", s(&b["hottest_part"], "ref").to_string().into()), ("c", format!("{:.0}", num(&b["hottest_part"]["celsius"])).into())])) }
            for r in b["risks"].as_array().into_iter().flatten() { d = d.child(div().text_color(c("warn")).child(risk(r))) }
            d = d.child(tf("gpui.mgmt.thermal.range", &[("lo", format!("{:.0}", num(&b["range_c"][0])).into()), ("hi", format!("{:.0}", num(&b["range_c"][1])).into())]))
                .child(tf("gpui.mgmt.thermal.air", &[("c", three(num(&b["ambient_c"])).into())]))
                .child(tf("gpui.mgmt.thermal.heat", &[("parts", unit(num(&b["parts_w"]), "W").into()), ("copper", unit(num(&b["copper_w"]), "W").into()), ("out", unit(num(&b["out_w"]), "W").into())]));
            let mut left: Vec<String> = b["left_out"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            if let Some(n) = b["left_out_more"].as_u64().filter(|n| *n > 0) { left.push(format!("+{n}")) }
            if !left.is_empty() { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.thermal.left", &[("what", left.join(", ").into())]))) }
            let guess: Vec<&str> = b["guessed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if !guess.is_empty() { d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.thermal.film.nomass", &[("what", guess.join(", ").into())]))) }
            for w in b["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) { d = d.child(div().text_color(c("warn")).child(trs(w))) }
            d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.thermal.assumed", &[])));
        }
        "error" => d = d.child(div().text_color(c("bad")).child(trs(s(b, "reason")))),
        _ => {
            let what: Vec<String> = b["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).map(need).collect();
            d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.heat.lacks", &[("what", what.join(", ").into())])));
        }
    }
    list.child(top).child(d)
}
/// The parts' estimated temperatures, under the nets in the same list. `beside`: the board's own estimate is above them.
fn heat(mut list: Stateful<Div>, d: &Value, beside: bool, sel: Option<&str>, light: bool, cx: &mut Context<Backplane>) -> Stateful<Div> {
    let c = |n: &str| theme::color(light, n);
    let rows: Vec<Value> = d["rows"].as_array().cloned().unwrap_or_default();
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf("gpui.mgmt.heat.parts", &[("n", (rows.len() as u64 + d["more"].as_u64().unwrap_or(0)).into())])));
    if !s(d, "ask").is_empty() { top = top.child(btn(cx, light, "mgmt:heat:ask".into(), tf("gpui.mgmt.power.ask", &[]), false, "heatask".into())) }
    list = list.child(top);
    if rows.is_empty() { return list.child(div().px_2().py_2().text_color(c("faint")).child(tf("gpui.mgmt.heat.none", &[]))) }
    list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(22.)).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().child(tf("gpui.mgmt.heat.part", &[]))).child(column(0).child(tf("gpui.mgmt.heat.watts", &[])))
        .child(column(1).id("heat-junction").tooltip(crate::keys::tip(&tf("gpui.mgmt.heat.junction.tip", &[]), "", light)).child(tf("gpui.mgmt.heat.junction", &[]))));
    for r in &rows {
        let part = s(r, "ref").to_string(); let on = sel == Some(part.as_str());
        let tone = match s(r, "tone") { "" => "text", t => t }.to_string();
        let mut row = crate::ui::with_rect(div().id(SharedString::from(format!("heat-{part}"))), { let n = part.clone(); move || format!("mgmt:heat:row:{n}") })
            .flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(24.)).border_b_1().border_color(c("line")).cursor_pointer().relative()
            .when(on, |x| x.bg(c("raise")).child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(c("accent")))).hover(|x| x.bg(c("panel")));
        row = match estimate(r) {
            Some(t) => row.child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(part.clone()))
                .child(column(0).child(unit(r["watts"].as_f64().unwrap_or(0.0), "W"))).child(column(1).text_color(c(&tone)).child(t)),
            None => {
                let what: Vec<String> = r["missing"].as_array().into_iter().flatten().filter_map(Value::as_str).map(need).collect();
                let say = if r["status"] == "error" { tf("gpui.mgmt.power.failed", &[]) } else { tf("gpui.mgmt.heat.lacks", &[("what", what.join(", ").into())]) };
                row.child(div().flex_shrink_0().child(part.clone())).child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_right().text_color(c(&tone)).child(say))
            }
        };
        list = list.child(row.on_click(cx.listener(move |this, _, _, cx| select(this, "ref", &part, cx))));
        if on { list = list.child(heat_detail(r, light, cx)) }
    }
    // beside the board's own figure, a part's can read cooler than the map
    if beside && rows.iter().any(|r| r["status"] == "estimated") {
        list = list.child(div().flex_shrink_0().px_2().py_1().border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("faint")).child(tf("gpui.mgmt.heat.alone", &[])));
    }
    list
}

/// The simulated cases (the hub's kicad/cases.rs): the circuit as it should be, and with each fault. What a pressed one says is the hub's.
fn cases(mut list: Stateful<Div>, d: &Value, sel: Option<&str>, map: Option<&str>, film: Option<(&str, bool)>, run: Option<(&str, &str)>, told: Option<&str>, kicad: bool, light: bool, cx: &mut Context<Backplane>) -> Stateful<Div> {
    let c = |n: &str| theme::color(light, n);
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf("gpui.mgmt.cases.title", &[])));
    if !s(d, "ask").is_empty() { top = top.child(btn(cx, light, "mgmt:case:ask".into(), tf("gpui.mgmt.power.ask", &[]), false, "caseask".into())) }
    list = list.child(top);
    let rows: Vec<Value> = d["rows"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() { return list.child(div().px_2().py_2().text_color(c("faint")).child(tf(if d["working"].is_null() { "gpui.mgmt.cases.none" } else { "gpui.mgmt.thermal.film.working" }, &[]))) }
    for r in &rows {
        let name = s(r, "case").to_string(); let on = sel == Some(name.as_str());
        let past = r["past"].as_u64().unwrap_or(0);
        let say = if past > 0 { tf("gpui.mgmt.cases.past", &[("n", past.into())]) } else if r["limits"].as_array().is_some_and(|l| !l.is_empty()) { tf("gpui.mgmt.cases.fine", &[]) } else { String::new() };
        let tone = match s(r, "tone") { "" => "dim", t => t }.to_string();
        let row = crate::ui::with_rect(div().id(SharedString::from(format!("case-{name}"))), { let n = name.clone(); move || format!("mgmt:case:row:{n}") })
            .flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(24.)).border_b_1().border_color(c("line")).cursor_pointer().relative()
            .when(on, |x| x.bg(c("raise")).child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(c("accent")))).hover(|x| x.bg(c("panel")))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name.clone())).child(div().flex_shrink_0().text_color(c(&tone)).child(say));
        list = list.child(row.on_click(cx.listener(move |this, _, _, cx| select_case(this, &name, cx))));
        if on { list = list.child(case_detail(r, map, film.filter(|f| f.0 == s(r, "case")).map(|f| f.1), run.filter(|x| x.0 == s(r, "case")).map(|x| x.1), told == Some(s(r, "case")), kicad, light, cx)) }
    }
    list
}
/// `film`: how the case warms is on show (true) or being worked out.
fn case_detail(r: &Value, map: Option<&str>, film: Option<bool>, playing: Option<&str>, telling: bool, kicad: bool, light: bool, cx: &mut Context<Backplane>) -> Div {
    let c = |n: &str| theme::color(light, n);
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let list = |k: &str| r[k].as_array().cloned().unwrap_or_default();
    let name = s(r, "case");
    let mut d = div().flex_shrink_0().flex().flex_col().gap(px(2.)).pl(px(14.)).pr_2().py_1().bg(c("panel")).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"));
    if r["stale"] == true { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.cases.stale", &[]))) }
    d = d.child(div().flex().items_center().gap_1().child(div().flex_1().child(tf("gpui.mgmt.power.map", &[])))
        .children(MAPS.map(|(kind, label)| btn(cx, light, format!("mgmt:case:map:{kind}"), tf(label, &[]), map == Some(kind), format!("casemap:{kind}:{name}")))));
    if has_steps(r) { d = d.child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:case:steps:{name}"), tf("gpui.mgmt.step.show", &[]), telling, format!("steps:{name}")))) }
    if r["run"].is_object() { d = d.child(div().flex().items_center().gap_1().child(div().flex_1().child(tf("gpui.mgmt.start.run", &[])))
        .children(MAPS.map(|(kind, label)| btn(cx, light, format!("mgmt:case:run:{kind}"), tf(label, &[]), playing == Some(kind), format!("caserun:{kind}:{name}"))))) }
    if r["film"] == true { d = d.child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:case:touch:{name}"), tf("gpui.mgmt.touch.show", &[]), map == Some("touch"), format!("casemap:touch:{name}")))) }
    if r["film"] == true { d = d.child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:case:film:{name}"), tf(if film == Some(false) { "gpui.mgmt.thermal.film.working" } else { "gpui.mgmt.thermal.film" }, &[]), film == Some(true), format!("casefilm:{name}")))) }
    if kicad && map.is_some() { d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.map.kicad", &[]))) }
    for l in list("limits") {
        let (v, u) = (num(&l["value"]), s(&l, "unit"));
        let least = l["least"].as_f64().filter(|m| v < *m || l["most"].is_null());
        d = d.child(div().when(l["over"] == true, |x| x.text_color(c("bad"))).child(tf(if least.is_some() { "gpui.mgmt.cases.limit.least" } else { "gpui.mgmt.cases.limit.most" }, &[("what", s(&l, "what").to_string().into()), ("value", unit(v, u).into()), ("limit", unit(least.unwrap_or(num(&l["most"])), u).into())])))
            .child(div().text_color(c("faint")).child(s(&l, "source").to_string()));
    }
    let beside = list("nets").iter().any(|n| n["was"].is_number());
    let cell = |t: String| div().w(crate::scale::tpx(84.)).flex_shrink_0().flex().justify_end().whitespace_nowrap().child(t);
    let line = |first: String, was: String, now: String, head: bool| div().flex().items_center().gap_2().when(head, |x| x.mt_1().border_b_1().border_color(c("line"))).when(!head, |x| x.text_color(c("text")))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(first)).when(beside, |x| x.child(cell(was))).child(cell(now));
    for (title, rows, id, key, before, u) in [("gpui.mgmt.cases.volts", "nets", "net", "volts", "was", "V"), ("gpui.mgmt.cases.amps", "parts", "ref", "amps", "was_amps", "A"), ("gpui.mgmt.cases.watts", "parts", "ref", "watts", "was_watts", "W")] {
        d = d.child(line(tf(title, &[]), tf("gpui.mgmt.cases.was", &[]), if beside { tf("gpui.mgmt.cases.now", &[]) } else { String::new() }, true));
        for p in list(rows).iter().filter(|p| u != "W" || num(&p[key]) > 0.0 || num(&p[before]) > 0.0) {
            d = d.child(line(s(p, id).to_string(), p[before].as_f64().map(|v| unit(v, u)).unwrap_or_default(), unit(num(&p[key]), u), false));
        }
    }
    let m = &r["copper"];
    if m.is_object() { d = d.child(div().child(tf("gpui.mgmt.power.most", &[("what", trs(s(m, "what")).into()), ("amps", unit(num(&m["amps"]), "A").into()), ("limit", unit(num(&m["limit_amps"]), "A").into())]))) }
    let over = r["copper_over"].as_u64().unwrap_or(0);
    if over > 0 { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.power.over", &[("n", over.into())]))) }
    for l in list("left_out") { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.cases.left", &[("net", s(&l, "net").to_string().into()), ("why", trs(s(&l, "why")).into())]))) }
    if !s(r, "note").is_empty() { d = d.child(s(r, "note").to_string()) }
    d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.cases.assumed", &[])))
        .child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:case:forget:{name}"), trs("Remove"), false, format!("forgetcase:{name}"))))
}

pub fn body(app: &mut Backplane, d: &Value, light: bool, cx: &mut Context<Backplane>) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    if d.is_null() { return super::mgmt::panel_state(app, "power", light, tf("gpui.mgmt.power.reading", &[]), true) }
    if s(d, "board").is_empty() { return super::mgmt::panel_state(app, "power", light, tf("gpui.mgmt.power.noboard", &[]), false) }
    let rows: Vec<Value> = d["rows"].as_array().cloned().unwrap_or_default();
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf("gpui.mgmt.power.nets", &[("n", (rows.len() as u64 + d["more"].as_u64().unwrap_or(0)).into())])));
    top = top.child(btn(cx, light, "mgmt:power:compare".into(), tf("gpui.mgmt.power.compare", &[]), app.screens.mgmt.power_pick || d["against"].is_object(), "compare".into()));
    if !s(d, "ask").is_empty() { top = top.child(btn(cx, light, "mgmt:power:ask".into(), tf("gpui.mgmt.power.ask", &[]), false, "ask".into())) }
    let picks = app.screens.mgmt.power_pick.then(|| versions(d, light, cx));
    let than = d["against"].is_object().then(|| against(&d["against"], light));
    let mut list = div().id("power-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().text_size(crate::scale::tpx(12.));
    let sel = app.screens.mgmt.power_sel.clone();
    super::netmap::follow(app, d);
    // a film of what the board no longer is goes
    if app.screens.mgmt.power_film.as_ref().is_some_and(|f| f.2.is_some() && !f.0.contains(&film_of(d, &f.3, !app.screens.mgmt.power_run.is_empty()))) { app.screens.mgmt.power_film = None }
    let asked = app.screens.mgmt.power_film.as_ref().is_some_and(|f| f.2.is_none() && f.3.is_empty());
    let heats = case_film(app).map(|c| (c.to_string(), app.screens.mgmt.film().is_some()));
    let heats = heats.as_ref().map(|(c, on)| (c.as_str(), *on));
    let map = app.screens.mgmt.power_map.want.as_ref().map(|w| w.kind.clone());
    let plays = app.screens.mgmt.power_film.as_ref().filter(|_| !app.screens.mgmt.power_run.is_empty()).map(|f| (f.3.clone(), app.screens.mgmt.power_run.clone()));
    let plays = plays.as_ref().map(|(c, k)| (c.as_str(), k.as_str()));
    let told = app.screens.mgmt.power_steps.as_ref().map(|x| x.case.clone());
    let picked = |of: &str| sel.as_ref().filter(|x| x.0 == of).map(|x| x.1.as_str());
    // what a fault does stands over the nets once there is a case; until then it is an offer at the foot
    let (faults, kicad) = (d["cases"]["rows"].as_array().is_some_and(|r| !r.is_empty()), app.screens.kicad.is_some());
    list = starts(list, d, app.screens.mgmt.power_map.want.as_ref(), &app.screens.mgmt.power_map.next, film_on(app), asked, light, cx);
    list = advice(list, d, light, cx);
    if faults { list = cases(list, &d["cases"], picked("case"), map.as_deref(), heats, plays, told.as_deref(), kicad, light, cx) }
    if rows.is_empty() { list = list.child(div().px_2().py_2().text_color(c("faint")).child(tf("gpui.mgmt.power.none", &[]))) }
    else { list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(22.)).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().child(tf("gpui.mgmt.power.net", &[]))).child(column(0).child(tf("gpui.mgmt.power.drop", &[]))).child(column(1).child(tf("gpui.mgmt.power.loss", &[])))
        .child(column(2).id("power-load").tooltip(crate::keys::tip(&tf("gpui.mgmt.power.load.tip", &[]), "", light)).child(tf("gpui.mgmt.power.load", &[])))) }
    for r in &rows {
        let net = s(r, "net").to_string(); let on = picked("net") == Some(net.as_str());
        let tone = match s(r, "tone") { "" => "text", t => t }.to_string();
        let mut row = crate::ui::with_rect(div().id(SharedString::from(format!("power-{net}"))), { let n = net.clone(); move || format!("mgmt:power:row:{n}") })
            .flex_shrink_0().flex().flex_col().px_2().border_b_1().border_color(c("line")).cursor_pointer().relative()
            .when(on, |x| x.bg(c("raise")).child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(c("accent")))).hover(|x| x.bg(c("panel")));
        let line = div().flex().items_center().gap_2().h(crate::scale::tpx(24.)).child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(net.clone()));
        row = row.child(match numbers(r) {
            Some([v, w, l]) => line.child(column(0).child(v)).child(column(1).child(w)).child(column(2).text_color(c(&tone)).child(l)),
            None => line.child(div().flex_shrink_0().text_color(c(&tone)).child(tf(if r["status"] == "error" { "gpui.mgmt.power.failed" } else { "gpui.mgmt.power.notcomputed" }, &[]))),
        });
        if r["was"].is_object() {
            let tone = match s(&r["change"], "tone") { "" => "dim", t => t }.to_string();
            let line = div().flex().items_center().gap_2().pb_1().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(div().flex_1());
            let line = match changes(r) {
                Some(x) if x.iter().any(|x| x != "=") => x.into_iter().enumerate().fold(line, |l, (i, x)| l.child(column(i).text_color(c(&tone)).child(x))),
                x => line.child(div().text_color(c("faint")).child(tf(if x.is_some() { "gpui.mgmt.power.compare.same" } else { "gpui.mgmt.power.compare.not" }, &[]))),
            };
            row = row.child(line);
        }
        list = list.child(row.on_click(cx.listener(move |this, _, _, cx| select(this, "net", &net, cx))));
        if on { list = list.child(detail(r, map.as_deref(), app.screens.kicad.is_some(), light, cx)) }
    }
    if d["thermal"].is_object() { list = thermal(list, &d["thermal"], map_on(app, "temperature"), asked, app.screens.kicad.is_some(), light, cx) }
    if d["heat"].is_object() { list = heat(list, &d["heat"], d["thermal"]["status"] == "estimated", picked("ref"), light, cx) }
    if !faults && d["cases"].is_object() { list = cases(list, &d["cases"], None, None, None, None, None, kicad, light, cx) }
    div().size_full().flex().flex_col().child(top).children(picks).children(than).child(list).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test] fn power_numbers_read_in_units_of_their_size() {
        for (v, t) in [(0.0, "0 V"), (0.0123456, "12.3 mV"), (0.00004, "0.04 mV"), (0.9996, "1000 mV"), (1.0, "1 V"), (12.34, "12.3 V"), (250.0, "250 V")] { assert_eq!(unit(v, "V"), t) }
        assert_eq!([0.0, 0.004, 0.42, 1.5].map(percent), ["0%", "<1%", "42%", "150%"]);
    }
    #[test] fn power_a_map_asked_for_goes_to_a_page_that_draws_it() {
        let v = |open: &str| json!({"open": open});
        assert_eq!(["board", "split", "schematic", "3d", "files"].map(|o| (draws(&v(o), false, false), draws(&v(o), true, false), draws(&v(o), false, true))), [(true, true, true), (true, true, true), (false, true, false), (false, false, true), (false, false, false)]);
    }
    #[test] fn power_a_run_outlives_a_new_temperature_and_not_a_new_board() {
        let d = |heat: &str, run: &str| json!({"thermal": {"id": heat}, "cases": {"rows": [{"case": "a"}, {"case": "b", "run": {"of": run}}]}});
        assert_eq!(film_of(&d("1", "x"), "b", true), film_of(&d("2", "x"), "b", true));
        assert_ne!(film_of(&d("1", "x"), "b", true), film_of(&d("1", "y"), "b", true));
        assert_ne!(film_of(&d("1", "x"), "", false), film_of(&d("2", "x"), "", false));
        assert_eq!(film_of(&d("1", "x"), "gone", true), Value::Null);
    }
    #[test] fn power_an_entry_pressed_too_early_waits_for_its_map() {
        let d = |state: &str| json!({"starts": [{"id": "fault", "state": state}]});
        assert_eq!(["working", "ready", "ask"].map(|x| start_ready(&d(x), "fault")), [None, Some(true), Some(false)]);
        assert_eq!((start_ready(&Value::Null, "fault"), start_ready(&json!({}), "fault")), (None, Some(false)));
    }
    #[test] fn power_an_entry_says_what_a_press_shows() {
        crate::i18n::with_lang("en", || {
            let say = |v: Value| start_words(&v, false).2;
            assert_eq!(say(json!({"id": "fault", "state": "ready", "case": "Short", "kind": "voltage", "past": 3})), "Short: 3 past their limits");
            assert_eq!(say(json!({"id": "voltage", "state": "ready", "net": "VCC", "kind": "voltage"})), "VCC");
            assert_eq!(say(json!({"id": "heat", "state": "ready", "kind": "temperature", "c": 157.2, "part": {"ref": "U3", "celsius": 159.4}})), "Hottest part: U3, ≈ 159 °C");
            assert_eq!(say(json!({"id": "heat", "state": "ask", "ask": "heat"})), "Not simulated yet. Press to ask the agent.");
        });
    }
    #[test] fn heat_an_estimate_is_whole_degrees_and_marked() {
        assert_eq!(estimate(&json!({"status": "estimated", "junction_c": 36.75})), Some("≈ 37 °C".into()));
        for st in ["missing_data", "error"] { assert_eq!(estimate(&json!({"status": st})), None) }
    }
    #[test] fn power_a_change_has_its_sign() {
        let r = |d: f64, w: f64, l: f64| json!({"change": {"drop_mv": d, "loss_w": w, "load": l}});
        assert_eq!(changes(&r(12.0, -0.003, 0.5)), Some(["+12 mV".into(), "−3 mW".into(), "+50pp".into()]));
        assert_eq!(changes(&r(1200.0, 0.0, -0.004)), Some(["+1.2 V".into(), "=".into(), "−0.4pp".into()]));
        assert_eq!(changes(&json!({"was": {}})), None);
    }
    #[test] fn power_a_net_not_worked_out_has_no_number() {
        let r = json!({"status": "computed", "drop_mv": 12.5, "loss_w": 0.25, "load": 0.5});
        assert_eq!(numbers(&r), Some(["12.5 mV".into(), "250 mW".into(), "50%".into()]));
        for st in ["not_computed", "error"] { let mut x = r.clone(); x["status"] = json!(st); assert_eq!(numbers(&x), None) }
    }
}
