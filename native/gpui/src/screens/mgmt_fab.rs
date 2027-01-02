//! The Fab panel (screens/mgmt.rs hosts it; the hub's fab/panel.rs publishes `mgmt.fab.<digest>`): the project's fab and tier, whether its
//! limits are in the project's DRC rules (and a press that writes them), the board setup minimums under the fab's (Apply, on the person's
//! press), the project's own rules that allow less (conflicts), what changed since the project last looked (Seen), and the limits with
//! the day each was read: the date opens its source page. Every decision is the hub's; pure rules first, tested.
use crate::{hub::Command, i18n::{tf, trs}, screens::settings::Secret, theme, Backplane};
use gpui::{prelude::*, *};
use serde_json::{json, Value};

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
/// The DRC section's state in words, and the button that writes it (None when it is in sync or there is no KiCad project).
pub fn drc_words(state: &str) -> (&'static str, Option<&'static str>) {
    match state {
        "current" => ("The fab's limits are in the DRC rules", None), // i18n-ok: English the draw passes through trs
        "stale" => ("KiCad's DRC checks older fab limits", Some("Update the limits")), // i18n-ok: English the draw passes through trs
        "none" => ("KiCad's DRC does not check the fab's limits yet", Some("Add the limits")), // i18n-ok: English the draw passes through trs
        _ => ("No KiCad project for DRC rules", None), // i18n-ok: English the draw passes through trs
    }
}
/// The tier in words.
pub fn tier_words(t: &str) -> &'static str { if t == "extra" { "costs-more limits" } else { "base-price limits" } } // i18n-ok: English the draw passes through trs
fn num(x: &Value, k: &str) -> String { x[k].as_f64().map(|f| format!("{f}")).unwrap_or_default() }
/// A suggestion as a sentence: what the board setup allows, and the fab's limit.
pub fn suggestion_line(x: &Value) -> String {
    tf("gpui.mgmt.fab.suggest", &[("what", trs(s(x, "label")).into()), ("project", num(x, "project").into()), ("fab", num(x, "fab").into())])
}
/// The hub's conflict line (host fab/drc.rs: `rule "NAME" allows CONSTRAINT HAVE, under the fab's NEED (WHAT)`) as what is wrong and what to do.
/// A line that does not read so is said as the hub wrote it, with nothing to do beside it.
fn conflict_lines(line: &str) -> (String, Option<String>) {
    let parts = || {
        let (rule, rest) = line.strip_prefix("rule \"")?.rsplit_once("\" allows ")?; // i18n-ok: the hub's words, read not drawn
        let (have, rest) = rest.split_once(", under the fab's ")?; // i18n-ok: the hub's words, read not drawn
        let (need, what) = rest.strip_suffix(')')?.split_once(" (")?;
        Some((rule, have.split_once(' ')?.1, need, what))
    };
    let Some((rule, have, need, what)) = parts() else { return (trs(line), None) };
    (tf("gpui.mgmt.fab.conflict", &[("rule", rule.to_string().into()), ("have", have.to_string().into()), ("what", trs(what).into()), ("need", need.to_string().into())]),
        Some(tf("gpui.mgmt.fab.conflict.how", &[("need", need.to_string().into())])))
}

fn review_line(d: &Value) -> String {
    let rv = &d["review"];
    let running = rv["running"] == true;
    if running { trs("Reviewing the design…") } else if rv["at"].is_null() { trs("No design review yet") } else {
        tf("gpui.mgmt.fab.review", &[("must", rv["counts"]["error"].as_u64().unwrap_or(0).into()), ("should", rv["counts"]["warning"].as_u64().unwrap_or(0).into()), ("notes", rv["counts"]["info"].as_u64().unwrap_or(0).into()), ("scope", s(rv, "scope").to_string().into())])
    }
}

fn expanded(project: &str, selected: Option<&str>) -> bool {
    !project.is_empty() && Some(project) == selected
}

fn toggle_limits(app: &mut Backplane, cx: &mut Context<Backplane>) {
    let m = &mut app.screens.mgmt;
    m.fab_limits_project = if expanded(&m.project, m.fab_limits_project.as_deref()) {
        None
    } else {
        Some(m.project.clone())
    };
    app.ui_epoch += 1;
    cx.notify();
}

// Only copy visible engineering data. Never include the agent request or launch a turn.
fn fab_summary(d: &Value) -> Option<String> {
    if !d.is_object() || !s(d, "error").is_empty() { return None }
    let mut lines = vec![
        format!("{} · {} · {}", trs(s(d, "board")), trs(tier_words(s(d, "tier"))), s(d, "updated")),
        review_line(d),
        trs(drc_words(s(&d["drc"], "state")).0),
    ];
    for conflict in d["conflicts"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let (wrong, how) = conflict_lines(conflict);
        lines.push(format!("- {wrong} {}", how.unwrap_or_default()).trim_end().to_string()); // i18n-ok: translated sentences behind a dash
    }
    for x in d["suggestions"].as_array().into_iter().flatten() {
        lines.push(format!("- {}", suggestion_line(x)));
    }
    if let Some(changes) = d["changed"].as_array().filter(|v| !v.is_empty()) {
        lines.push(trs("Changed since you last looked"));
        lines.extend(changes.iter().filter_map(Value::as_str).map(|x| format!("- {x}")));
    }
    Some(lines.join("\n"))
}

fn copy_summary(app: &mut Backplane, cx: &mut Context<Backplane>) {
    if let Some(text) = fab_summary(&app.screens.mgmt.data("fab")) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let m = &mut app.screens.mgmt;
        m.fab_copied += 1; let n = m.fab_copied; m.fab_copied_shown = true;
        app.ui_epoch += 1; cx.notify();
        // the button says so for two seconds; a later press keeps it longer
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |app, cx| if app.screens.mgmt.fab_copied == n { app.screens.mgmt.fab_copied_shown = false; app.ui_epoch += 1; cx.notify(); });
        }).detach();
    }
}

/// One of the panel's buttons: `fab.profile {pro, action, key?}`; the hub publishes the panel again after it.
pub fn press(app: &mut Backplane, action: &str, key: &str, cx: &mut Context<Backplane>) {
    let pro = app.screens.mgmt.project.clone(); if pro.is_empty() { return }
    let mut p = json!({"pro": pro, "action": action}); if !key.is_empty() { p["key"] = json!(key) }
    eprintln!("GPUI_LOG {}", json!({"event": "fab_press", "action": action, "key": key}));
    let _ = app.tx.try_send(Command::Rpc("fab.profile".into(), Secret(p), "mgmt"));
    app.ui_epoch += 1; cx.notify();
}
/// Datasheets: the hub's request for the agent-judged review, sent as the person's message in the pane's thread.
pub fn judge(app: &mut Backplane, cx: &mut Context<Backplane>) {
    let text = app.screens.mgmt.data("fab")["review"]["judge"].as_str().unwrap_or("").to_string();
    let tid = crate::screens::attach::raw_id(app.data["thread"]["id"].as_str().unwrap_or("")).to_string();
    if text.is_empty() || tid.is_empty() { return }
    let msg = format!("m{}-judge", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    eprintln!("GPUI_LOG {}", json!({"event": "fab_judge", "thread": tid}));
    let _ = app.tx.try_send(Command::Rpc("turn.start".into(), Secret(json!({"thread": tid, "text": text, "msg": msg})), "mgmt"));
    app.ui_epoch += 1; cx.notify();
}
/// The proposed stackup taken: `fab.profile {pro, action: "stackup", id}`.
pub fn press_stackup(app: &mut Backplane, id: &str, cx: &mut Context<Backplane>) {
    let pro = app.screens.mgmt.project.clone(); if pro.is_empty() { return }
    let _ = app.tx.try_send(Command::Rpc("fab.profile".into(), Secret(json!({"pro": pro, "action": "stackup", "id": id})), "mgmt"));
    app.ui_epoch += 1; cx.notify();
}
/// The e2e harness's controls: the DRC button, each Apply, Seen and Refresh (`mgmt:fab:<what>`).
pub fn controls(m: &super::mgmt::Mgmt) -> Vec<(String, String, String)> {
    if m.peek()["open"] != "fab" { return vec![] }
    let d = m.data("fab"); let mut v: Vec<(String, String, String)> = vec![];
    if !d.is_object() || !s(&d, "error").is_empty() { return v }
    v.push(("mgmt:fab:copy".into(), "Copy".into(), "fab:copy".into())); // i18n-ok: ctl ids
    if d["limits"].as_array().is_some_and(|v| !v.is_empty()) {
        v.push(("mgmt:fab:limits".into(), "Limit".into(), "fab:limits".into())); // i18n-ok: ctl ids
    }
    if drc_words(s(&d["drc"], "state")).1.is_some() { v.push(("mgmt:fab:drc".into(), "DRC".into(), "fab:drc".into())) } // i18n-ok: English the draw passes through trs
    for x in d["suggestions"].as_array().into_iter().flatten() { v.push((format!("mgmt:fab:apply:{}", s(x, "key")), s(x, "key").into(), format!("fab:apply:{}", s(x, "key")))) }
    if d["changed"].as_array().map_or(false, |a| !a.is_empty()) { v.push(("mgmt:fab:seen".into(), "Seen".into(), "fab:seen".into())) } // i18n-ok: ctl ids
    v.push(("mgmt:fab:refresh".into(), "Refresh".into(), "fab:refresh".into())); // i18n-ok: ctl ids
    if d["review"]["running"] != true { v.push(("mgmt:fab:review".into(), "Review".into(), "fab:review".into())) } // i18n-ok: ctl ids
    if !d["review"]["at"].is_null() { v.push(("mgmt:fab:checks".into(), "Findings".into(), "fab:checks".into())) } // i18n-ok: ctl ids
    if !s(&d["review"], "judge").is_empty() { v.push(("mgmt:fab:judge".into(), "Datasheets".into(), "fab:judge".into())) } // i18n-ok: ctl ids
    v
}
pub fn act(app: &mut Backplane, a: &str, cx: &mut Context<Backplane>) {
    match a { "copy" => copy_summary(app, cx), "limits" => toggle_limits(app, cx), "drc" | "seen" | "refresh" | "review" => press(app, a, "", cx), "checks" => crate::screens::mgmt::toggle(app, "checks", cx), "judge" => judge(app, cx), _ => if let Some(k) = a.strip_prefix("apply:") { press(app, "apply", k, cx) } }
}

/// The button that fixes a thing the panel says is wrong: outlined, so it stands out from the others.
fn fix(cx: &mut Context<Backplane>, light: bool, id: String, label: &str, on: impl Fn(&mut Backplane, &mut Context<Backplane>) + 'static) -> AnyElement {
    div().flex_shrink_0().border_1().border_color(theme::color(light, "accent")).child(btn(cx, light, id, label, on)).into_any_element()
}
fn btn(cx: &mut Context<Backplane>, light: bool, id: String, label: &str, on: impl Fn(&mut Backplane, &mut Context<Backplane>) + 'static) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    let rect = id.clone();
    crate::ui::with_rect(div().id(SharedString::from(id)), move || rect).flex_shrink_0().h(crate::scale::tpx(22.)).px_2().flex().items_center().text_size(crate::scale::tpx(11.)).cursor_pointer()
        .bg(c("raise")).hover(|s| s.bg(c("line"))).child(trs(label)).on_click(cx.listener(move |this, _, _, cx| { on(this, cx); cx.notify(); })).into_any_element()
}

/// The hub's line about parts it could not check (host review/mod.rs `parts_line`), whole however narrow the panel; None when it has none.
pub fn parts_row(line: &str, light: bool, rect: &'static str) -> Option<gpui::Stateful<Div>> {
    let c = |n: &str| theme::color(light, n);
    (!line.is_empty()).then(|| crate::ui::with_rect(div().id(rect), move || rect.into()).flex_shrink_0().px_2().py_1().border_b_1().border_color(c("line")).text_size(crate::scale::tpx(12.)).text_color(c("text")).child(trs(line)))
}

/// One thing the panel says: its words in a block of their own that wraps, what to do about it dimmed under them, the button in a row under
/// that. All are rows of the list itself: beside a button the words were painted on one line and behind it, and a row inside the words' block
/// had its button at the left.
fn item_rows(words: &str, tone: &str, how: Option<&str>, button: Option<AnyElement>, light: bool) -> Vec<Div> {
    let c = |n: &str| theme::color(light, n);
    let mut rows = vec![div().flex_shrink_0().px_2().pt_1().text_color(c(tone)).child(words.to_string())];
    if let Some(how) = how { rows.push(div().flex_shrink_0().px_2().text_color(c("dim")).child(how.to_string())) }
    if let Some(b) = button { rows.push(div().flex_shrink_0().flex().items_center().px_2().pt_1().child(div().flex_1().min_w_0()).child(b)) }
    let last = rows.pop().expect("the words").pb_1().border_b_1().border_color(c("line")); rows.push(last);
    rows
}

pub fn body(app: &mut Backplane, d: &Value, light: bool, cx: &mut Context<Backplane>) -> AnyElement {
    let c = |n: &str| theme::color(light, n);
    if d.is_null() { return div().p_3().text_size(crate::scale::tpx(12.)).text_color(c("faint")).child(trs("Reading the fab's profile…")).into_any_element() }
    if !s(d, "error").is_empty() { return div().p_3().text_size(crate::scale::tpx(12.)).text_color(c("warn")).child(s(d, "error").to_string()).into_any_element() }
    // the top: the fab, the day its limits were read, Copy and Refresh; under them the board and tier the limits are for
    let read = tf("gpui.mgmt.fab.readon", &[("day", s(d, "updated").to_string().into())]);
    let copy = if app.screens.mgmt.fab_copied_shown { "Copied" } else { "Copy summary" }; // i18n-ok: English the draw passes through trs
    let top = div().flex_shrink_0().min_h(crate::scale::tpx(super::head::ROW_H)).flex().flex_wrap().items_center().gap_x_2().gap_y_1().px_2().py_1().border_b_1().border_color(c("rule")).text_size(crate::scale::tpx(11.))
        .child(div().flex_shrink_0().flex().items_center().gap_2()
            .child(div().flex_shrink_0().text_color(c("text")).child(trs("The fab")))
            .child(div().flex_shrink_0().text_color(c("dim")).child(read)))
        // together, on a line of their own when the panel is too narrow for them beside the title
        .child(div().flex_shrink_0().ml_auto().flex().items_center().gap_2()
            .child(btn(cx, light, "mgmt:fab:copy".into(), copy, copy_summary))
            .child(btn(cx, light, "mgmt:fab:refresh".into(), "Refresh", |a, cx| press(a, "refresh", "", cx)))) // i18n-ok: English the draw passes through trs
        .child(div().w_full().text_color(c("dim")).child(format!("{} · {}", trs(s(d, "board")), trs(tier_words(s(d, "tier"))))));
    let mut list = div().id("fab-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().text_size(crate::scale::tpx(12.));
    // what needs the person comes first: conflicts, board setup minimums under the fab's, limits KiCad does not check
    let (words, button) = drc_words(s(&d["drc"], "state"));
    let conflicts: Vec<&str> = d["conflicts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let suggestions = d["suggestions"].as_array().cloned().unwrap_or_default();
    if button.is_some() || !conflicts.is_empty() || !suggestions.is_empty() {
        list = list.child(div().flex_shrink_0().px_2().pt_2().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(trs("To fix")));
    }
    for x in conflicts { let (wrong, how) = conflict_lines(x); list = list.children(item_rows(&wrong, "bad", how.as_deref(), None, light)) }
    for x in &suggestions {
        let key = s(x, "key").to_string();
        let raise = tf("gpui.mgmt.fab.raise", &[("fab", num(x, "fab").into())]);
        let b = fix(cx, light, format!("mgmt:fab:apply:{key}"), &raise, move |a, cx| press(a, "apply", &key, cx));
        list = list.children(item_rows(&suggestion_line(x), "warn", None, Some(b), light));
    }
    let (tone, why) = if button.is_some() { ("warn", Some(trs("They go into the project's DRC rules. Your own rules stay as they are."))) } else { ("dim", None) };
    let button = button.map(|b| fix(cx, light, "mgmt:fab:drc".into(), b, |a, cx| press(a, "drc", "", cx)));
    list = list.children(item_rows(&trs(words), tone, why.as_deref(), button, light));
    // the design review: its last run's verdict and counts; its findings are in the Checks list
    let rv = &d["review"];
    let running = rv["running"] == true;
    let line = review_line(d);
    let bad = rv["counts"]["error"].as_u64().unwrap_or(0) > 0;
    list = list.child(div().flex_shrink_0().px_2().py_1()
        .text_color(c(if bad { "bad" } else { "dim" })).child(line));
    let mut row = div().flex_shrink_0().flex().flex_wrap().items_center().gap_2().px_2().py_1()
        .border_b_1().border_color(c("line"));
    if !rv["at"].is_null() { row = row.child(btn(cx, light, "mgmt:fab:checks".into(), "See findings", |a, cx| crate::screens::mgmt::toggle(a, "checks", cx))) } // i18n-ok: English the draw passes through trs
    if !running { row = row.child(btn(cx, light, "mgmt:fab:review".into(), "Run design review", |a, cx| press(a, "review", "", cx))) } // i18n-ok: English the draw passes through trs
    if !s(rv, "judge").is_empty() { row = row.child(btn(cx, light, "mgmt:fab:judge".into(), "Ask the agent to check the datasheets", |a, cx| judge(a, cx))) } // i18n-ok: English the draw passes through trs
    if !running || !rv["at"].is_null() || !s(rv, "judge").is_empty() {
        list = list.child(row);
    }
    // a DRC or ERC that did not run, with why: without it a run that found nothing reads as a clean one
    if !running { for x in rv["not_run"].as_array().into_iter().flatten().filter_map(Value::as_str) { list = list.child(div().flex_shrink_0().px_2().py_1().border_b_1().border_color(c("line")).text_color(c("warn")).child(trs(x))) } }
    // the BOM lines the parts service left open: under the verdict and never cut short, and no colour of a fault
    if !running { list = list.children(parts_row(s(rv, "parts_line"), light, "mgmt:fab:parts")) }
    // the stackup: the one picked, or the one proposed with Use
    let st = &d["stackup"];
    if let Some(id) = st["chosen"].as_str() {
        let id = id.to_string(); let proposed = st["by"] == "proposed";
        let line = tf("gpui.mgmt.fab.stackup", &[("id", id.clone().into()), ("w", st["outer_50_mm"].as_f64().map(|w| format!("{w}")).unwrap_or_default().into())]);
        let mut row = div().flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(28.)).border_b_1().border_color(c("line"))
            .child(div().flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().text_color(c(if proposed { "warn" } else { "dim" })).child(if proposed { format!("{} {line}", trs("Proposed:")) } else { line })); // i18n-ok: English the draw passes through trs
        if proposed { row = row.child(btn(cx, light, "mgmt:fab:stackup".into(), "Use", move |a, cx| press_stackup(a, &id, cx))) } // i18n-ok: English the draw passes through trs
        list = list.child(row);
    }
    let changed: Vec<Value> = d["changed"].as_array().cloned().unwrap_or_default();
    if !changed.is_empty() {
        let mut box_ = div().flex_shrink_0().flex().flex_col().px_2().py_1().gap_1().border_b_1().border_color(c("line"))
            .child(div().flex().items_center().gap_2().child(div().flex_1().text_color(c("warn")).child(trs("Changed since you last looked"))).child(btn(cx, light, "mgmt:fab:seen".into(), "Seen", |a, cx| press(a, "seen", "", cx)))); // i18n-ok: English the draw passes through trs
        for l in changed.iter().take(12) { box_ = box_.child(div().text_size(crate::scale::tpx(11.)).text_color(c("dim")).child(l.as_str().unwrap_or("").to_string())) }
        list = list.child(box_);
    }
    let count = d["limits"].as_array().map_or(0, Vec::len);
    let m = &app.screens.mgmt;
    let open = expanded(&m.project, m.fab_limits_project.as_deref());
    if count > 0 {
        let label = if open { format!("▾ {}", trs("Hide the limits")) } else { format!("▸ {}", tf("gpui.mgmt.fab.showlimits", &[("n", count.to_string().into())])) }; // i18n-ok: an arrow and translated words
        list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().py_1()
            .child(btn(cx, light, "mgmt:fab:limits".into(), &label, toggle_limits)));
    }
    if !open || count == 0 {
        return div().size_full().flex().flex_col().child(top).child(list).into_any_element()
    }
    // the limits: what it is, free, for more, the day read (opens the source)
    // the label's column has a width of its own: with only the room left over, a long label was painted on one line across the values
    let label_w = (app.screens.mgmt.panel_w - 40. - f32::from(crate::scale::tpx(228.))).max(60.);
    let w = |i: usize| -> Div { let cut = || div().flex_shrink_0().overflow_hidden().whitespace_nowrap().text_ellipsis(); match i { 0 => div().flex_shrink_0().w(px(label_w)), 1 | 2 => cut().w(crate::scale::tpx(72.)), _ => cut().w(crate::scale::tpx(84.)) } };
    list = list.child(div().flex_shrink_0().flex().items_center().gap_2().px_2().h(crate::scale::tpx(22.)).border_b_1().border_color(c("line")).text_size(crate::scale::tpx(11.)).text_color(c("dim"))
        .child(w(0).child(trs("Limit"))).child(w(1).child(trs("Base price"))).child(w(2).child(trs("Costs more"))).child(w(3).child(crate::i18n::t("gpui.mgmt.fab.readcol"))));
    for (i, l) in d["limits"].as_array().cloned().unwrap_or_default().into_iter().enumerate() {
        let side = if l["free"].is_object() { &l["free"] } else { &l["extra"] };
        let (url, day, derived) = (s(side, "source").to_string(), s(side, "fetched").to_string(), s(side, "confidence") != "published");
        let mark = if l["changed"] == true { "• " } else { "" };
        let label = format!("{mark}{}", trs(s(&l, "label")));
        let cell = |v: &Value| v["text"].as_str().map(str::to_string).unwrap_or_else(|| "—".into());
        list = list.child(div().id(SharedString::from(format!("fab-l-{i}"))).flex_shrink_0().flex().items_center().gap_2().px_2().min_h(crate::scale::tpx(22.)).border_b_1().border_color(c("line"))
            .child(w(0).text_color(c(if l["changed"] == true { "warn" } else if l["inherited"] == true { "dim" } else { "text" })).child(label))
            .child(w(1).child(cell(&l["free"]))).child(w(2).text_color(c("dim")).child(cell(&l["extra"])))
            .child(w(3).id(SharedString::from(format!("fab-src-{i}"))).text_color(c("faint")).cursor_pointer().hover(|x| x.text_color(c("text")))
                .child(if derived { format!("{day}*") } else { day }).on_click(move |_, _, cx| { if url.starts_with("https://") { cx.open_url(&url) } })));
    }
    list = list.child(div().p_2().text_size(crate::scale::tpx(11.)).text_color(c("faint")).child(trs("* worked out from the fab's page (a mil in mm, a ring from a diameter). Dimmed: the rigid board's value, where this board's page says nothing else. A date opens the page it was read from.")));
    div().size_full().flex().flex_col().child(top).child(list).into_any_element()
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use super::*;
    #[cfg(target_os = "linux")]
    use core::prelude::v1::test;
    #[cfg(target_os = "linux")]
    #[test] fn the_drc_lines_words_wrap_above_the_button() {
        let o = crate::screens::size_matrix::child("screens::mgmt_fab::tests::the_drc_line_in_a_window", &crate::tmp::dir("fab-drc-line")).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    #[cfg(target_os = "linux")]
    #[test] #[ignore = "opens a window: the_drc_lines_words_wrap_above_the_button runs it in a home of its own"]
    fn the_drc_line_in_a_window() {
        type Rows = fn(&str, AnyElement) -> Vec<Div>;
        /// The panel and its list as `body` nests them.
        struct Panel(&'static str, f32, Rows);
        impl Render for Panel {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let button = div().flex_shrink_0().h(crate::scale::tpx(22.)).px_2().flex().items_center().child("Write").into_any_element();
                let list = div().id("fab-rows").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().text_size(crate::scale::tpx(12.)).children((self.2)(self.0, button));
                div().w(px(self.1)).h(px(500.)).font_family(crate::art::MONO).child(div().size_full().flex().flex_col().child(list))
            }
        }
        fn rows(words: &str, button: AnyElement) -> Vec<Div> { item_rows(words, "warn", None, Some(button), false) }
        /// The words beside the button, as they were drawn on one line and behind it: the check below must see that.
        fn beside(words: &str, button: AnyElement) -> Vec<Div> {
            vec![div().flex_shrink_0().flex().items_center().gap_2().px_2().py_0p5().min_h(crate::scale::tpx(28.)).border_b_1().child(div().flex_1().min_w_0().child(words.to_string())).child(button)]
        }
        gpui::enable_headless_windows();
        Application::headless().run(|cx| {
            crate::art::load_fonts(cx); gpui::audit::enable();
            // where the words and the button's label are painted: [x, y, w, h]
            let mut painted = |words: &'static str, width: f32, rows: Rows| {
                let w: AnyWindowHandle = cx.open_window(Default::default(), |_, cx| cx.new(|_| Panel(words, width, rows))).unwrap().into();
                w.update(cx, |_, w, cx| w.draw(cx).clear()).unwrap();
                let frame: Value = serde_json::from_str(&gpui::audit::take()).unwrap();
                w.update(cx, |_, w, _| w.remove_window()).unwrap();
                let of = |button: bool| -> [f64; 4] { serde_json::from_value(frame["recs"].as_array().unwrap().iter().find(|r| r["k"] == "t" && (r["s"] == "Write") == button).expect("painted")["b"].clone()).unwrap() };
                (of(false), of(true))
            };
            // a sentence, and one long word without a space
            for words in ["Los límites del fabricante no están en las reglas DRC", "Leiterplattenherstellergrenzwertübernahmebestätigungsschaltfläche"] {
                let line = painted(words, 1000., rows).0[3];
                for width in [160., 344.] {
                    let mut wrong = |rows: Rows| {
                        let (text, button) = painted(words, width as f32, rows);
                        let right = button[0] + button[2];
                        [(text[3] < line * 1.5, "one line"), (text[0] + text[2] > width, "past the row"), (button[1] < text[1] + text[3], "the button over the words"), (right > width || right < width - 20., "the button not at the right")]
                            .iter().filter(|x| x.0).map(|x| format!("{words} at {width}: {}, words {text:?}, button {button:?}, a line is {line}", x.1)).collect::<Vec<_>>()
                    };
                    let found = wrong(rows); assert!(found.is_empty(), "{found:#?}");
                    assert!(!wrong(beside).is_empty(), "the check does not see the words beside the button at {width}");
                }
            }
            cx.spawn(async move |cx| cx.update(|cx| cx.quit())).detach();
        });
    }
}

#[cfg(test)]
mod guided_fab_tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn limits_start_closed_and_do_not_follow_a_project_switch() {
        assert!(!expanded("a", None));
        assert!(expanded("a", Some("a")));
        assert!(!expanded("b", Some("a")));
        assert!(!expanded("", Some("")));
    }

    #[test]
    fn a_conflict_says_what_is_wrong_and_what_to_do_in_the_persons_language() {
        let line = "rule \"BGA \"A\" fanout\" allows track_width 0.05mm, under the fab's 0.1mm (track width)";
        assert_eq!(conflict_lines(line), ("Your rule \"BGA \"A\" fanout\" allows 0.05mm for track width. The fab's limit is 0.1mm.".into(), Some("Raise it to 0.1mm or more in the project's DRC rules.".into())));
        let es = crate::i18n::with_lang("es", || conflict_lines(line));
        assert!(es.0.contains("ancho de pista") && es.1.unwrap().starts_with("Súbela a 0.1mm"), "{}", es.0);
        // a label with brackets of its own
        assert!(conflict_lines("rule \"a\" allows clearance 0.1mm, under the fab's 0.15mm (pad to pad (different nets))").0.contains("for pad to pad (different nets). The fab's limit is 0.15mm"));
        assert_eq!(conflict_lines("something else"), ("something else".into(), None));
    }

    #[test]
    fn copy_ignores_pending_or_failed_reads() {
        assert!(fab_summary(&Value::Null).is_none());
        assert!(fab_summary(&json!({"error":"offline"})).is_none());
    }

    #[test]
    fn copy_preserves_conflicts_and_changes_but_never_agent_instructions() {
        let data = json!({"board":"Board A","review":{"judge":"hidden-request"},
            "conflicts":["trace-1","trace-2"],"changed":["via-3"]});
        let summary = fab_summary(&data).unwrap();
        assert!(summary.starts_with("Board A"));
        assert!(summary.contains("- trace-1\n- trace-2"));
        assert!(summary.ends_with("- via-3"));
        assert!(!summary.contains("hidden-request"));
    }
}
