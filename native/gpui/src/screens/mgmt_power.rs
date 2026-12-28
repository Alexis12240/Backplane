//! The Power panel (screens/mgmt.rs hosts it; the hub's kicad/powerpanel.rs publishes `mgmt.power.<digest>`): a row for each net asked about
//! with `kicad_copper`, in the hub's order: the volts lost at its worst load, the watts lost in its copper, and how much of its limit the most
//! loaded track or via carries. A press selects the net in the open KiCad, lights it in the viewers and opens its loads under it. "Ask the
//! agent" sends the hub's request to fill the panel in. Pure rules first (units), tested.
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

fn call(app: &mut Backplane, method: &str, net: &str) {
    let p = json!({"project": app.screens.mgmt.project, "net": net});
    eprintln!("GPUI_LOG {}", json!({"event": "power", "method": method, "net": net}));
    let show = method == "mgmt.power.show";
    let _ = app.tx.try_send(Command::Rpc(method.into(), Secret(p), if show { "xsel" } else { "mgmt" }));
}
/// A row pressed: its net selected in KiCad and lit in the viewers (zoomed on there, with no editor in the pane), its loads shown; pressed
/// again, they fold away.
pub fn select(app: &mut Backplane, net: &str, cx: &mut Context<Backplane>) {
    if app.screens.mgmt.power_sel.as_deref() == Some(net) { app.screens.mgmt.power_sel = None; app.screens.mgmt.power_map = Default::default(); app.ui_epoch += 1; cx.notify(); return }
    app.screens.mgmt.power_sel = Some(net.to_string());
    app.screens.mgmt.power_map = Default::default();
    call(app, "mgmt.power.show", net);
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
    let mut v: Vec<(String, String, String)> = vec![("mgmt:power:ask".into(), "Ask".into(), "power:ask".into())]; // i18n-ok: ctl ids
    for r in m.data("power")["rows"].as_array().into_iter().flatten() {
        let n = s(r, "net");
        v.push((format!("mgmt:power:row:{n}"), n.to_string(), format!("power:row:{n}")));
        if m.power_sel.as_deref() == Some(n) && r["status"] == "computed" { for (kind, label) in MAPS { v.push((format!("mgmt:power:map:{kind}"), tf(label, &[]), format!("power:map:{kind}:{n}"))) } }
        if m.power_sel.as_deref() == Some(n) { v.push((format!("mgmt:power:forget:{n}"), "Remove".into(), format!("power:forget:{n}"))) } // i18n-ok: ctl ids
    }
    v
}
pub fn act(app: &mut Backplane, a: &str, cx: &mut Context<Backplane>) {
    if a == "ask" { ask(app, cx) }
    else if let Some(n) = a.strip_prefix("row:") { select(app, n, cx) }
    else if let Some((kind, n)) = a.strip_prefix("map:").and_then(|x| x.split_once(':')) { super::netmap::toggle(app, n, kind); app.ui_epoch += 1; cx.notify() }
    else if let Some(n) = a.strip_prefix("forget:") { call(app, "mgmt.power.forget", n); cx.notify() }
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
    if !s(r, "reason").is_empty() { d = d.child(div().text_color(c(if r["status"] == "error" { "bad" } else { "text" })).child(s(r, "reason").to_string())) }
    for l in r["loads"].as_array().into_iter().flatten() {
        d = d.child(div().flex().items_center().gap_2().child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(c("text")).child(s(l, "pad").to_string()))
            .child(div().flex_shrink_0().child(unit(num(&l["amps"]), "A"))).child(column(0).text_color(c("text")).child(unit(num(&l["drop_mv"]) / 1000.0, "V"))));
    }
    let more = r["more_loads"].as_u64().unwrap_or(0);
    if more > 0 { d = d.child(div().child(tf("gpui.mgmt.power.moreloads", &[("n", more.into())]))) }
    let hot = &r["hot"];
    if hot.is_object() { d = d.child(div().child(tf("gpui.mgmt.power.hot", &[("c", three(num(&hot["copper_c"])).into()), ("drop", unit(num(&hot["drop_mv"]) / 1000.0, "V").into()), ("loss", unit(num(&hot["loss_w"]), "W").into())]))) }
    let m = &r["most_loaded"];
    if m.is_object() { d = d.child(div().child(tf("gpui.mgmt.power.most", &[("what", s(m, "what").to_string().into()), ("amps", unit(num(&m["amps"]), "A").into()), ("limit", unit(num(&m["limit_amps"]), "A").into())]))) }
    let over = r["over"].as_u64().unwrap_or(0);
    if over > 0 { d = d.child(div().text_color(c("warn")).child(tf("gpui.mgmt.power.over", &[("n", over.into())]))) }
    for w in r["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) { d = d.child(div().text_color(c("warn")).child(w.to_string())) }
    let net = s(r, "net");
    if r["status"] == "computed" {
        d = d.child(div().flex().items_center().gap_1().child(div().flex_1().child(tf("gpui.mgmt.power.map", &[])))
            .children(MAPS.map(|(kind, label)| btn(cx, light, format!("mgmt:power:map:{kind}"), tf(label, &[]), map == Some(kind), format!("map:{kind}:{net}")))));
        if kicad && map.is_some() { d = d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.map.kicad", &[]))) }
    }
    d.child(div().text_color(c("faint")).child(tf("gpui.mgmt.power.assumed", &[("c", three(num(&r["copper_c"])).into()), ("um", three(num(&r["plating_um"])).into())])))
        .child(div().flex().justify_end().child(btn(cx, light, format!("mgmt:power:forget:{net}"), trs("Remove"), false, format!("forget:{net}"))))
}

pub fn body(app: &mut Backplane, d: &Value, light: bool, cx: &mut Context<Backplane>) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    if d.is_null() { return super::mgmt::panel_state(app, "power", light, tf("gpui.mgmt.power.reading", &[]), true) }
    if s(d, "board").is_empty() { return super::mgmt::panel_state(app, "power", light, tf("gpui.mgmt.power.noboard", &[]), false) }
    let rows: Vec<Value> = d["rows"].as_array().cloned().unwrap_or_default();
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf("gpui.mgmt.power.nets", &[("n", (rows.len() as u64 + d["more"].as_u64().unwrap_or(0)).into())])));
    if !s(d, "ask").is_empty() { top = top.child(btn(cx, light, "mgmt:power:ask".into(), tf("gpui.mgmt.power.ask", &[]), false, "ask".into())) }
    let mut list = div().id("power-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().text_size(crate::scale::tpx(12.));
    if rows.is_empty() {
        list = list.child(div().px_2().py_2().text_color(c("faint")).child(tf("gpui.mgmt.power.none", &[])));
        return div().size_full().flex().flex_col().child(top).child(list).into_any_element()
    }
    list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(22.)).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().child(tf("gpui.mgmt.power.net", &[]))).child(column(0).child(tf("gpui.mgmt.power.drop", &[]))).child(column(1).child(tf("gpui.mgmt.power.loss", &[])))
        .child(column(2).id("power-load").tooltip(crate::keys::tip(&tf("gpui.mgmt.power.load.tip", &[]), "", light)).child(tf("gpui.mgmt.power.load", &[]))));
    let sel = app.screens.mgmt.power_sel.clone();
    super::netmap::follow(app, d);
    let map = app.screens.mgmt.power_map.want.as_ref().map(|w| w.1.clone());
    for r in &rows {
        let net = s(r, "net").to_string(); let on = sel.as_deref() == Some(net.as_str());
        let tone = match s(r, "tone") { "" => "text", t => t }.to_string();
        let mut row = crate::ui::with_rect(div().id(SharedString::from(format!("power-{net}"))), { let n = net.clone(); move || format!("mgmt:power:row:{n}") })
            .flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(24.)).border_b_1().border_color(c("line")).cursor_pointer().relative()
            .when(on, |x| x.bg(c("raise")).child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(c("accent")))).hover(|x| x.bg(c("panel")))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(net.clone()));
        row = match numbers(r) {
            Some([v, w, l]) => row.child(column(0).child(v)).child(column(1).child(w)).child(column(2).text_color(c(&tone)).child(l)),
            None => row.child(div().flex_shrink_0().text_color(c(&tone)).child(tf(if r["status"] == "error" { "gpui.mgmt.power.failed" } else { "gpui.mgmt.power.notcomputed" }, &[]))),
        };
        list = list.child(row.on_click(cx.listener(move |this, _, _, cx| select(this, &net, cx))));
        if on { list = list.child(detail(r, map.as_deref(), app.screens.kicad.is_some(), light, cx)) }
    }
    div().size_full().flex().flex_col().child(top).child(list).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test] fn power_numbers_read_in_units_of_their_size() {
        for (v, t) in [(0.0, "0 V"), (0.0123456, "12.3 mV"), (0.00004, "0.04 mV"), (0.9996, "1000 mV"), (1.0, "1 V"), (12.34, "12.3 V"), (250.0, "250 V")] { assert_eq!(unit(v, "V"), t) }
        assert_eq!([0.0, 0.004, 0.42, 1.5].map(percent), ["0%", "<1%", "42%", "150%"]);
    }
    #[test] fn power_a_net_not_worked_out_has_no_number() {
        let r = json!({"status": "computed", "drop_mv": 12.5, "loss_w": 0.25, "load": 0.5});
        assert_eq!(numbers(&r), Some(["12.5 mV".into(), "250 mW".into(), "50%".into()]));
        for st in ["not_computed", "error"] { let mut x = r.clone(); x["status"] = json!(st); assert_eq!(numbers(&x), None) }
    }
}
