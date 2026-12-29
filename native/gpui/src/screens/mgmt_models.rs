//! The 3D models panel (screens/mgmt.rs hosts it; the hub's kicad/modelpanel.rs publishes `mgmt.models.<digest>`): the board's parts by how well
//! their 3D model shows them, the worst first. A press lights a row's parts and opens what can be done: the better model the hub found, a file
//! of the person's own, the maker's by the agent or the web, a quarter turn, and the earlier model back. Pure rules first, tested.
use crate::{hub::Command, i18n::{tf, trs}, screens::settings::Secret, theme, Backplane};
use gpui::{prelude::*, *};
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
/// A grade's words, and whether its parts want a better model.
pub fn grade(g: &str) -> (&'static str, bool) {
    match g { "none" => ("gpui.mgmt.models.none", true), "missing" => ("gpui.mgmt.models.missing", true), "simple" => ("gpui.mgmt.models.simple", true), "generic" => ("gpui.mgmt.models.generic", false), _ => ("gpui.mgmt.models.own", false) }
}
/// A model's file name, without the folders it is in.
pub fn file(path: &str) -> &str { path.rsplit(['/', '\\']).next().unwrap_or(path) }
/// What a row is called beside its references: the part number, else its values, else its footprint.
pub fn what(r: &Value) -> String {
    if !s(r, "mpn").is_empty() { return s(r, "mpn").into() }
    let v: Vec<&str> = r["values"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if v.is_empty() { s(r, "footprint").rsplit(':').next().unwrap_or("").into() } else { v.join(", ") }
}
/// The panel's last change: what is said of it, and its tone.
#[derive(Clone, Default)]
pub struct Ui { pub sel: String, pub note: Option<(String, &'static str)>, pub busy: bool }

fn refs_of(app: &Backplane, id: &str) -> Vec<Value> {
    app.screens.mgmt.data("models")["rows"].as_array().into_iter().flatten().find(|r| s(r, "id") == id).and_then(|r| r["refs"].as_array().cloned()).unwrap_or_default()
}
fn change(app: &mut Backplane, method: &str, mut p: Value, cx: &mut Context<Backplane>) {
    if app.screens.mgmt.models.busy { return }
    p["project"] = json!(app.screens.mgmt.project);
    p["thread"] = json!(crate::screens::attach::raw_id(app.data["thread"]["id"].as_str().unwrap_or("")));
    eprintln!("GPUI_LOG {}", json!({"event": "models", "method": method}));
    app.screens.mgmt.models.busy = app.tx.try_send(Command::Rpc(method.into(), Secret(p), "models")).is_ok();
    if app.screens.mgmt.models.busy { app.screens.mgmt.models.note = Some((tf("gpui.mgmt.models.busy", &[]), "dim")) }
    app.ui_epoch += 1; cx.notify();
}
/// The 3D views go to the pressed row's first part.
pub fn look(app: &mut Backplane, at: &Value, cx: &mut Context<Backplane>) {
    let (Some(x), Some(y)) = (at["at"][0].as_f64(), at["at"][1].as_f64()) else { return };
    let (half, back) = (at["half"].as_f64().unwrap_or(1.0) as f32, at["back"] == true);
    for p in app.screens.solids.values() { p.update(cx, |p, cx| { p.look_at([x as f32, y as f32], half, back); cx.notify(); }) }
}
/// The hub's answer to a change.
pub fn got(app: &mut Backplane, v: &Value) {
    let ui = &mut app.screens.mgmt.models;
    ui.busy = false;
    ui.note = Some(if v["ok"] != true { (crate::hub::rpc_error(v), "bad") }
        else if v["result"]["saved"] == true { (tf("gpui.mgmt.models.done", &[("n", v["result"]["changed"].as_u64().unwrap_or(0).into())]), "dim") }
        else { (tf("gpui.mgmt.models.unsaved", &[]), "warn") });
    eprintln!("GPUI_LOG {}", json!({"event": "models_done", "ok": v["ok"], "error": v["error"]}));
}
/// A file of the person's, picked in the system's window. It is on this machine: a hub on another says that it does not have it.
fn choose(id: String, cx: &mut Context<Backplane>) {
    let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = picked.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        let _ = this.update(cx, |app, cx| { let refs = refs_of(app, &id); change(app, "mgmt.models.set", json!({"refs": refs, "path": path.to_string_lossy()}), cx) });
    }).detach();
}
/// The harness's controls: a row each, and the open row's buttons.
pub fn controls(m: &super::mgmt::Mgmt) -> Vec<(String, String, String)> {
    if m.peek()["open"] != "models" { return vec![] }
    let d = m.data("models");
    let mut v: Vec<(String, String, String)> = vec![];
    if d["fills"].as_u64().unwrap_or(0) > 0 { v.push(("mgmt:models:fill".into(), "Fill".into(), "models:fill".into())) } // i18n-ok: ctl ids
    for r in d["rows"].as_array().into_iter().flatten() {
        let id = s(r, "id");
        v.push((format!("mgmt:models:row:{id}"), id.into(), format!("models:row:{id}")));
        if m.models.sel == id { for (a, _) in buttons(r) { v.push((format!("mgmt:models:{a}"), a.into(), format!("models:{a}:{id}"))) } }
    }
    v
}
/// The open row's buttons, by what the hub says of it: each one's action and words.
pub fn buttons(r: &Value) -> Vec<(&'static str, &'static str)> {
    let (own, back, part) = (r["grade"] == "own", r["back"] == true, !s(r, "mpn").is_empty());
    let mut v = vec![];
    if r["offer"].is_object() { v.push(("use", if r["offer"]["from"] == "library" { "gpui.mgmt.models.use.library" } else { "gpui.mgmt.models.use.project" })) }
    v.push(("file", "gpui.mgmt.models.choose"));
    if !own && !s(r, "ask").is_empty() { v.push(("ask", "gpui.mgmt.models.ask")) }
    if !own && part { v.push(("search", "gpui.mgmt.models.search")) }
    if back && !s(r, "model").is_empty() { v.push(("turn", "gpui.mgmt.models.turn")) }
    if back { v.push(("back", "gpui.mgmt.models.back")) }
    v
}
pub fn act(app: &mut Backplane, a: &str, cx: &mut Context<Backplane>) {
    if a == "fill" { change(app, "mgmt.models.fill", json!({}), cx); return }
    let Some((what, id)) = a.split_once(':') else { return };
    let row = app.screens.mgmt.data("models")["rows"].as_array().into_iter().flatten().find(|r| s(r, "id") == id).cloned().unwrap_or_default();
    let refs = row["refs"].clone();
    match what {
        "row" => {
            let ui = &mut app.screens.mgmt.models;
            let on = ui.sel != id;
            ui.sel = if on { id.into() } else { String::new() };
            if !ui.busy { ui.note = None }
            if on {
                let p = json!({"project": app.screens.mgmt.project, "refs": refs});
                let _ = app.tx.try_send(Command::Rpc("mgmt.models.show".into(), Secret(p), "xsel"));
                if app.screens.kicad.is_none() { app.screens.xprobe.zoom = Some((String::new(), std::time::Instant::now())); }
            }
            app.ui_epoch += 1; cx.notify();
        }
        "use" => change(app, "mgmt.models.set", json!({"refs": refs, "path": row["offer"]["path"]}), cx),
        "turn" => change(app, "mgmt.models.turn", json!({"refs": refs}), cx),
        "back" => change(app, "mgmt.models.back", json!({"refs": refs}), cx),
        "file" => choose(id.into(), cx),
        "ask" => super::mgmt_power::ask(app, s(&row, "ask").to_string(), cx),
        "search" => /* i18n-ok: a web search, model names are English everywhere */ if let Some(u) = super::mgmt_bom::web_search_url(&format!("{} {} STEP 3D model", s(&row, "mfr"), s(&row, "mpn")), "") { cx.open_url(&u) },
        _ => {}
    }
}

/// What a pressed row says under itself, and its buttons.
fn detail(r: &Value, folder: &str, busy: bool, light: bool, cx: &mut Context<Backplane>) -> Div {
    let c = |n: &str| theme::color(light, n);
    let num = |v: &Value| super::mgmt_power::three(v.as_f64().unwrap_or(0.0));
    let named = |k: &str, path: &str, n: &Value| tf(k, &[("file", file(path).to_string().into()), ("n", n.as_u64().unwrap_or(0).into())]);
    let mut d = div().flex_shrink_0().flex().flex_col().gap(px(2.)).pl(px(14.)).pr_2().py_1().bg(c("panel")).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().child(s(r, "footprint").to_string()));
    let model = s(r, "model");
    if !model.is_empty() { d = d.child(div().child(named(if r["faces"].is_u64() { "gpui.mgmt.models.now" } else { "gpui.mgmt.models.now.file" }, model, &r["faces"]))) }
    let o = &r["offer"];
    if o.is_object() { d = d.child(div().text_color(c("text")).child(named(if o["from"] == "library" { "gpui.mgmt.models.found.library" } else { "gpui.mgmt.models.found.project" }, s(o, "path"), &o["faces"]))) }
    let f = &r["fit"];
    if r["back"] == true && f.is_object() {
        let of = [("w", num(&f["model"][0]).into()), ("l", num(&f["model"][1]).into()), ("h", num(&f["model"][2]).into()), ("pw", num(&f["part"][0]).into()), ("pl", num(&f["part"][1]).into())];
        d = d.child(if f["ok"] == true { div().child(tf("gpui.mgmt.models.fits", &of)) } else { div().text_color(c("warn")).child(tf("gpui.mgmt.models.misfit", &of)) });
    }
    let id = s(r, "id");
    let acts = div().flex().flex_wrap().gap_1().py_1().children(buttons(r).into_iter().map(|(a, words)| button(cx, light, busy, format!("mgmt:models:{a}"), tf(words, &[]), format!("{a}:{id}"))));
    d = d.child(acts);
    if !o.is_object() && r["grade"] != "own" {
        let mpn = s(r, "mpn");
        d = d.child(div().text_color(c("faint")).child(if mpn.is_empty() { tf("gpui.mgmt.models.nompn", &[]) } else { tf("gpui.mgmt.models.how", &[("mpn", mpn.to_string().into()), ("folder", folder.to_string().into())]) }));
    }
    d
}
fn button(cx: &mut Context<Backplane>, light: bool, busy: bool, id: String, label: String, action: String) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    let rect = id.clone();
    crate::ui::with_rect(div().id(SharedString::from(id)), move || rect).flex_shrink_0().h(crate::scale::tpx(22.)).px_2().flex().items_center().text_size(crate::scale::tpx(11.)).bg(c("raise"))
        .map(|d| if busy { d.text_color(c("faint")) } else { d.text_color(c("text")).cursor_pointer().hover(|s| s.bg(c("line"))) })
        .child(label).on_click(cx.listener(move |this, _, _, cx| { cx.stop_propagation(); act(this, &action, cx) })).into_any_element()
}

pub fn body(app: &mut Backplane, d: &Value, light: bool, cx: &mut Context<Backplane>) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    if d.is_null() { return super::mgmt::panel_state(app, "models", light, tf("gpui.mgmt.models.reading", &[]), true) }
    if s(d, "board").is_empty() { return super::mgmt::panel_state(app, "models", light, tf("gpui.mgmt.power.noboard", &[]), false) }
    let ui = app.screens.mgmt.models.clone();
    let poor = d["badge"]["n"].as_u64().unwrap_or(0);
    let mut top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().items_center().gap_2().px_2().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(if poor > 0 { tf("gpui.mgmt.models.poor", &[("n", poor.into())]) } else { tf("gpui.mgmt.models.good", &[]) }));
    let fills = d["fills"].as_u64().unwrap_or(0);
    if fills > 0 { top = top.child(button(cx, light, ui.busy, "mgmt:models:fill".into(), tf("gpui.mgmt.models.fill", &[("n", fills.into())]), "fill".into())) }
    let mut list = div().id("models-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().text_size(crate::scale::tpx(12.));
    if let Some((note, tone)) = &ui.note { list = list.child(div().flex_shrink_0().px_2().py_1().border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c(tone)).child(note.clone())) }
    let mut last = String::new();
    for r in d["rows"].as_array().into_iter().flatten() {
        let (id, g) = (s(r, "id").to_string(), s(r, "grade"));
        if g != last {
            last = g.into();
            let (words, warn) = grade(g);
            list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().min_h(crate::scale::tpx(22.)).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
                .child(div().flex_1().min_w_0().when(warn, |x| x.text_color(c("warn"))).child(tf(words, &[]))).child(div().flex_shrink_0().child(d["counts"][g].to_string())));
        }
        let on = ui.sel == id;
        let refs: Vec<&str> = r["refs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let shown = if refs.len() > 4 { format!("{} +{}", refs[..4].join(", "), refs.len() - 4) } else { refs.join(", ") };
        let row = crate::ui::with_rect(div().id(SharedString::from(format!("models-{id}"))), { let n = id.clone(); move || format!("mgmt:models:row:{n}") })
            .flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(24.)).border_b_1().border_color(c("line")).cursor_pointer().relative()
            .when(on, |x| x.bg(c("raise")).child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(c("accent")))).hover(|x| x.bg(c("panel")))
            .child(div().flex_shrink_0().child(shown))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(c("dim")).child(what(r)))
            .when(r["offer"].is_object(), |x| x.child(div().flex_shrink_0().text_size(crate::scale::tpx(11.)).text_color(c("accent")).child(tf("gpui.mgmt.models.better", &[]))));
        let press = format!("row:{id}");
        list = list.child(row.on_click(cx.listener(move |this, _, _, cx| act(this, &press, cx))));
        if on { list = list.child(detail(r, s(d, "folder"), ui.busy, light, cx)) }
    }
    let more = d["more"].as_u64().unwrap_or(0);
    if more > 0 { list = list.child(div().p_2().text_color(c("faint")).child(tf("gpui.mgmt.models.more", &[("n", more.into())]))) }
    div().size_full().flex().flex_col().child(top).child(list).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test] fn a_row_is_named_and_has_the_buttons_that_can_do_something() {
        let r = json!({"grade": "missing", "footprint": "L:SOT-23", "values": ["1k", "2k"], "offer": {"from": "library"}});
        assert_eq!((what(&r).as_str(), file("${X}/a.3dshapes/b.step")), ("1k, 2k", "b.step"));
        let of = |r: &Value| buttons(r).iter().map(|b| b.0).collect::<Vec<_>>().join(" ");
        assert_eq!(of(&r), "use file");
        assert_eq!(of(&json!({"grade": "generic", "mpn": "LM358", "ask": "x"})), "file ask search");
        assert_eq!(of(&json!({"grade": "own", "mpn": "LM358", "ask": "x", "back": true, "model": "m.step"})), "file turn back");
        assert_eq!(of(&json!({"grade": "none", "back": true})), "file back");
    }
}
