//! The Power panel (screens/mgmt.rs hosts it; the hub's kicad/powerpanel.rs publishes `mgmt.power.<digest>`): a row for each net asked about
//! with `kicad_copper`, in the hub's order: the volts lost at its worst load, the watts lost in its copper, and how much of its limit the most
//! loaded track or via carries. A press selects the net in the open KiCad, lights it in the viewers and opens its loads under it. "Ask the
//! agent" sends the hub's request to fill the panel in. "Compare" lists the board's commits; with one picked, each row says under itself what
//! changed since it, for the same loads. Pure rules first (units), tested.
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

/// A difference with its sign, "=" for none: "+12 mV", "−3 mW".
fn signed(v: f64, words: impl Fn(f64) -> String) -> String { if v == 0.0 { "=".into() } else { format!("{}{}", if v > 0.0 { "+" } else { "−" }, words(v.abs())) } } // i18n-ok: a sign and a number
/// What changed in a row's volts, watts and share of the limit (in points); None when there is nothing to compare.
pub fn changes(r: &Value) -> Option<[String; 3]> {
    let c = &r["change"];
    Some([signed(c["drop_mv"].as_f64()? / 1000.0, |v| unit(v, "V")), signed(c["loss_w"].as_f64()?, |v| unit(v, "W")), signed(c["load"].as_f64()?, |v| format!("{}pp", three(v * 100.0)))]) // i18n-ok: a number and its unit
}

fn call(app: &mut Backplane, method: &str, key: &str, value: &str) {
    let p = json!({"project": app.screens.mgmt.project, key: value});
    eprintln!("GPUI_LOG {}", json!({"event": "power", "method": method, key: value}));
    let show = method == "mgmt.power.show";
    let _ = app.tx.try_send(Command::Rpc(method.into(), Secret(p), if show { "xsel" } else { "mgmt" }));
}
/// A row pressed: its net selected in KiCad and lit in the viewers (zoomed on there, with no editor in the pane), its loads shown; pressed
/// again, they fold away.
pub fn select(app: &mut Backplane, net: &str, cx: &mut Context<Backplane>) {
    if app.screens.mgmt.power_sel.as_deref() == Some(net) { app.screens.mgmt.power_sel = None; app.ui_epoch += 1; cx.notify(); return }
    app.screens.mgmt.power_sel = Some(net.to_string());
    call(app, "mgmt.power.show", "net", net);
    if app.screens.kicad.is_none() { app.screens.xprobe.zoom = Some((String::new(), std::time::Instant::now())); }
    app.ui_epoch += 1; cx.notify();
}
/// The hub's request to fill the panel in, sent as the person's message in the pane's thread.
fn ask(app: &mut Backplane, cx: &mut Context<Backplane>) {
    let text = s(&app.screens.mgmt.data("power"), "ask").to_string();
    let tid = crate::screens::attach::raw_id(app.data["thread"]["id"].as_str().unwrap_or("")).to_string();
    if text.is_empty() || tid.is_empty() { return }
    let msg = format!("m{}-power", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    let _ = app.tx.try_send(Command::Rpc("turn.start".into(), Secret(json!({"thread": tid, "text": text, "msg": msg})), "mgmt"));
    app.ui_epoch += 1; cx.notify();
}
/// The e2e harness's controls: Ask, a row each, and the open row's Remove.
pub fn controls(m: &super::mgmt::Mgmt) -> Vec<(String, String, String)> {
    if m.peek()["open"] != "power" { return vec![] }
    let mut v: Vec<(String, String, String)> = vec![("mgmt:power:ask".into(), "Ask".into(), "power:ask".into()), ("mgmt:power:compare".into(), "Compare".into(), "power:compare".into())]; // i18n-ok: ctl ids
    if m.power_pick { for (i, x) in m.data("power")["versions"].as_array().into_iter().flatten().enumerate() { v.push((format!("mgmt:power:version:{i}"), s(x, "label").to_string(), format!("power:against:{}", s(x, "rev")))) } } // i18n-ok: ctl ids
    for r in m.data("power")["rows"].as_array().into_iter().flatten() {
        let n = s(r, "net");
        v.push((format!("mgmt:power:row:{n}"), n.to_string(), format!("power:row:{n}")));
        if m.power_sel.as_deref() == Some(n) { v.push((format!("mgmt:power:forget:{n}"), "Remove".into(), format!("power:forget:{n}"))) } // i18n-ok: ctl ids
    }
    v
}
pub fn act(app: &mut Backplane, a: &str, cx: &mut Context<Backplane>) {
    if a == "ask" { ask(app, cx) }
    else if let Some(n) = a.strip_prefix("row:") { select(app, n, cx) }
    else if let Some(n) = a.strip_prefix("forget:") { call(app, "mgmt.power.forget", "net", n); cx.notify() }
    else if a == "compare" {
        app.screens.mgmt.power_pick ^= true;
        // the hub looks for new commits
        if app.screens.mgmt.power_pick { let _ = app.tx.try_send(Command::Rpc("mgmt.watch".into(), Secret(json!({"project": app.screens.mgmt.project})), "mgmt")); }
        app.ui_epoch += 1; cx.notify()
    }
    else if let Some(rev) = a.strip_prefix("against:") { app.screens.mgmt.power_pick = false; call(app, "mgmt.power.compare", "rev", rev); app.ui_epoch += 1; cx.notify() }
}

fn btn(cx: &mut Context<Backplane>, light: bool, id: String, label: String, action: String) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    let rect = id.clone();
    crate::ui::with_rect(div().id(SharedString::from(id)), move || rect).flex_shrink_0().h(crate::scale::tpx(22.)).px_2().flex().items_center().text_size(crate::scale::tpx(11.)).cursor_pointer()
        .bg(c("raise")).hover(|s| s.bg(c("line"))).child(label).on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); act(this, &action, cx) })).into_any_element()
}
/// The numbers' columns, right-aligned: volts, watts, share of the limit.
fn column(i: usize) -> Div { div().w(crate::scale::tpx([66., 66., 44.][i])).flex_shrink_0().flex().justify_end().whitespace_nowrap() }

/// What a pressed row says under itself: its loads, the most loaded piece, what is over, why there is no number, what was assumed.
fn detail(r: &Value, light: bool, cx: &mut Context<Backplane>) -> Div {
    let c = |n: &str| theme::color(light, n);
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    let mut d = div().flex_shrink_0().flex().flex_col().gap(px(2.)).pl(px(14.)).pr_2().py_1().bg(c("panel")).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().child(tf("gpui.mgmt.power.from", &[("source", s(r, "source").to_string().into()), ("amps", unit(num(&r["amps"]), "A").into())])));
    if !s(r, "reason").is_empty() { d = d.child(div().text_color(c(if r["status"] == "error" { "bad" } else { "text" })).child(s(r, "reason").to_string())) }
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
    if m.is_object() { d = d.child(div().child(tf("gpui.mgmt.power.most", &[("what", s(m, "what").to_string().into()), ("amps", unit(num(&m["amps"]), "A").into()), ("limit", unit(num(&m["limit_amps"]), "A").into())]))) }
    if let Some([drop, loss, load]) = numbers(&r["was"]) { d = d.child(div().child(tf("gpui.mgmt.power.compare.before", &[("drop", drop.into()), ("loss", loss.into()), ("load", load.into())]))) }
    else if !s(&r["was"], "reason").is_empty() { d = d.child(div().child(tf("gpui.mgmt.power.compare.reason", &[("reason", s(&r["was"], "reason").to_string().into())]))) }
    let over = r["over"].as_u64().unwrap_or(0);
    if over > 0 { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.power.over", &[("n", over.into())]))) }
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) { d = d.child(div().text_color(c("warn")).child(w.to_string())) }
    let net = s(r, "net");
    d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.assumed", &[("c", three(num(&r["copper_c"])).into()), ("um", three(num(&r["plating_um"])).into())])))
        .child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:power:forget:{net}"), trs("Remove"), format!("forget:{net}"))))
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

pub fn body(app: &mut Backplane, d: &Value, light: bool, cx: &mut Context<Backplane>) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    if d.is_null() { return super::mgmt::panel_state(app, "power", light, tf("gpui.mgmt.power.reading", &[]), true) }
    if s(d, "board").is_empty() { return super::mgmt::panel_state(app, "power", light, tf("gpui.mgmt.power.noboard", &[]), false) }
    let rows: Vec<Value> = d["rows"].as_array().cloned().unwrap_or_default();
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf("gpui.mgmt.power.nets", &[("n", (rows.len() as u64 + d["more"].as_u64().unwrap_or(0)).into())])));
    top = top.child(btn(cx, light, "mgmt:power:compare".into(), tf("gpui.mgmt.power.compare", &[]), "compare".into()));
    if !s(d, "ask").is_empty() { top = top.child(btn(cx, light, "mgmt:power:ask".into(), tf("gpui.mgmt.power.ask", &[]), "ask".into())) }
    let picks = app.screens.mgmt.power_pick.then(|| versions(d, light, cx));
    let than = d["against"].is_object().then(|| against(&d["against"], light));
    let mut list = div().id("power-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().text_size(crate::scale::tpx(12.));
    if rows.is_empty() {
        list = list.child(div().px_2().py_2().text_color(c("faint")).child(tf("gpui.mgmt.power.none", &[])));
        return div().size_full().flex().flex_col().child(top).children(picks).children(than).child(list).into_any_element()
    }
    list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(22.)).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().child(tf("gpui.mgmt.power.net", &[]))).child(column(0).child(tf("gpui.mgmt.power.drop", &[]))).child(column(1).child(tf("gpui.mgmt.power.loss", &[])))
        .child(column(2).id("power-load").tooltip(crate::keys::tip(&tf("gpui.mgmt.power.load.tip", &[]), "", light)).child(tf("gpui.mgmt.power.load", &[]))));
    let sel = app.screens.mgmt.power_sel.clone();
    for r in &rows {
        let net = s(r, "net").to_string(); let on = sel.as_deref() == Some(net.as_str());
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
        list = list.child(row.on_click(cx.listener(move |this, _, _, cx| select(this, &net, cx))));
        if on { list = list.child(detail(r, light, cx)) }
    }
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
