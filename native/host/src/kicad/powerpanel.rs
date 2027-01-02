//! The Power management panel (docs/MANAGEMENT.md, "Power"): for each net asked about with `kicad_copper` (kicad/copper.rs), the volts lost
//! in its copper, the watts, and its most loaded track or via. The hub keeps the last question of each net, per project
//! (`<home>/mgmt/power/<digest>.json`: the source pad and the loads, never an answer), and works them all out again when the board is saved.
//! Published as info `mgmt.power.<digest>`: {badge, board, starts, ask, more, rows, heat, cases, thermal, versions, against}. `starts` is what the
//! panel offers first, in plain words: each simulation there is to look at, and what a press on it shows or asks for. `thermal` is the whole board's
//! estimated temperature (kicad/thermal.rs). `heat` is the parts asked about with `kicad_heat`
//! (kicad/heat.rs), kept and worked out the same way: {ask, more, rows}. RPCs: `mgmt.power.show {project, net | ref}` selects the net or part in
//! the open KiCad and lights it in the viewers; `mgmt.power.map {project, net, kind}` is the net's copper coloured by volts or current (kicad/copper_map.rs),
//! or without a net the board's temperature, drawn over the board, and with `case` a simulated case (kicad/cases.rs); `mgmt.power.film {project}` is how it gets there over
//! time, for the 3D view; `mgmt.power.forget {project, net | ref}` drops a row; `mgmt.power.compare {project, rev}` asks
//! the nets' questions of the board as that commit has it too, and each net's row then says what changed. Pure rules first (`keep`, `row`,
//! `beside`, `data`), tested.
use super::{cases, cases_run, cases_sheet, copper::{self, map::{self, Kind}}, embed, heat, thermal, formal::extract, kserve as ks, mgmt, pcb3d, xprobe};
use crate::{api::{Caller, Fut, RpcHandler}, files::{git, reach}, hub::Hub};
use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, time::Duration};

/// The nets (and the parts) a project keeps, the loads and warnings a row lists (it counts the other loads), and the published size (the info's own bound is 64 KiB).
const MAX_NETS: usize = 40;
const MAX_LOADS: usize = 8;
const MAX_CASES: usize = 12;
const MAX_WARNINGS: usize = 4;
const MAX_BYTES: usize = 60 * 1024;
/// The versions of the board offered to compare with, newest first, and how much of a commit's subject each shows.
const MAX_VERSIONS: usize = 30;
const MAX_LABEL: usize = 100;
/// Two results this near (as a share of the larger) are the same: less than the three digits shown.
const SAME: f64 = 5e-4;
/// How long after a client last showed a project its board is still looked at, and how often.
const WATCH_MS: u64 = 30 * 60_000;
const LOOK: Duration = Duration::from_secs(2);

/// What the panel's button sends the agent as the person's message.
const ASK: &str = "Fill in this board's Power panel: for each supply net, find the pad its current comes from and the pads that draw it, take each load's amps from the datasheets or the schematic, and ask kicad_copper about that net. Do the ground return too. Say where each current comes from, and ask me about any you cannot find instead of guessing.";

/// The same for the parts' temperatures.
const ASK_HEAT: &str = "Estimate the temperature of this board's parts in the Power panel: find the parts that turn the most power into heat, and for each one take the watts from its currents and voltages, the thermal resistance from junction to air and the highest junction temperature from its datasheet, and ask kicad_heat about it. Ask me how hot the air around the board gets. Say where each number comes from, and leave out any you cannot find instead of guessing.";

// ---- the questions kept

/// What the button sends for the faults.
const ASK_RUN: &str = "Show this board at work, on the board itself: with kicad_sim's op case and its `run`, simulate a stretch of what the circuit does that the eye can follow (some blinks, a power-up, a button pressed), so that the 3D view plays the volts and the current along the tracks and the LEDs light by their current. Use the makers' models or their datasheets' numbers, give each LED the current its datasheet states its light at in `lamps`, and say in the note which parts are assumed and which have no model. Firmware is not run: if a programmable part drives something, ask me what its pins do or say what you assumed.";
const ASK_LIVE: &str = "Let me work the parts of this board by hand while its circuit runs: with kicad_sim's op case, put the circuit as it should be on the board, with its supply in `directives` and in `at` the connector it comes in by. Buttons, switches and potentiometers need no model: exclude them and the case puts them in by their symbol or footprint, and says which it could not. Use the makers' models or their datasheets' numbers for the rest, give each LED the current its datasheet states its light at in `lamps`, and say in the note which parts are assumed and which have no model.";
const ASK_CASES: &str = "Show on this board what happens when something fails: with kicad_sim (its skill, references/faults.md), put the circuit as it should be on the board with the op case, then a case for each fault worth looking at (a shorted capacitor, an overload, the supply reversed). Use the makers' models or their datasheets' numbers, say in each note which parts are assumed, and give every limit with the datasheet it was read in. Ask me about any number you cannot find instead of guessing.";

/// Which questions: the nets' (`kicad_copper`), the parts' (`kicad_heat`), or the simulated cases (`kicad_sim`'s op `case`, kicad/cases.rs). In the kept file each kind has its own list, and a question its name.
#[derive(Clone, Copy, PartialEq)]
enum Of { Nets, Parts, Cases }
impl Of {
    fn list(self) -> &'static str { match self { Of::Nets => "asks", Of::Parts => "heat", Of::Cases => "cases" } }
    fn name(self) -> &'static str {
        match self { Of::Nets => "net", Of::Parts => "ref", Of::Cases => "case" }
    }
    fn most(self) -> usize { if self == Of::Cases { MAX_CASES } else { MAX_NETS }  }
}
/// `asks` with this question in place of the last one about the same net or part, newest last, the oldest dropped past MAX_NETS.
fn keep(of: Of, mut asks: Vec<Value>, q: &Value) -> Vec<Value> {
    asks.retain(|a| a[of.name()] != q[of.name()]);
    asks.push(q.clone());
    let over = asks.len().saturating_sub(of.most());
    asks.drain(..over); asks
}
/// A question as it is kept: `kicad_copper`'s own arguments without the path.
fn kept(q: &copper::Ask) -> Value {
    json!({"net": q.net, "source": q.source, "loads": q.loads.iter().map(|(p, a)| json!({"pad": p, "amps": a})).collect::<Vec<_>>(), "copper_c": q.copper_c, "plating_um": q.plating_um})
}
fn file(home: &Path, pro: &str) -> PathBuf { home.join("mgmt").join("power").join(format!("{}.json", ks::digest(pro))) }
fn all_kept(home: &Path, pro: &str) -> Value { std::fs::read(file(home, pro)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn load(home: &Path, pro: &str, of: Of) -> Vec<Value> { all_kept(home, pro)[of.list()].as_array().cloned().unwrap_or_default() }
/// Changes a project's kept questions.
fn change(home: &Path, pro: &str, of: Of, f: impl FnOnce(Vec<Value>) -> Vec<Value>) -> Result<(), String> {
    write(home, pro, |all| all[of.list()] = json!(f(all[of.list()].as_array().cloned().unwrap_or_default())))
}
/// Changes what is kept of a project (its questions, and `against`: the version compared with, {rev, label, at}), one writer at a time.
fn write(home: &Path, pro: &str, f: impl FnOnce(&mut Value)) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (path, e) = (file(home, pro), |e: std::io::Error| format!("the Power panel's rows could not be kept: {e}"));
    let old = all_kept(home, pro);
    let mut all = json!({"project": pro, "against": old["against"]});
    for o in [Of::Nets, Of::Parts, Of::Cases] { all[o.list()] = json!(old[o.list()].as_array().cloned().unwrap_or_default()) }
    f(&mut all);
    let text = all.to_string();
    if let Some(d) = path.parent() { std::fs::create_dir_all(d).map_err(e)?; }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(e)?;
    crate::plat::fs::rename(&tmp, &path).map_err(e)
}

// ---- the rows

/// A question's row from `kicad_copper`'s answer to it, or the error it gave. `load`: the most loaded item's current over its limit.
/// `tone`: `bad` when the net cannot carry the current at all (an error), `warn` over a limit, `faint` when it was not worked out.
fn row(q: &Value, r: &Result<Value, String>) -> Value {
    let amps: f64 = q["loads"].as_array().into_iter().flatten().filter_map(|l| l["amps"].as_f64()).sum();
    let mut o = json!({"net": q["net"], "source": q["source"], "amps": amps, "copper_c": q["copper_c"], "plating_um": q["plating_um"]});
    let v = match r { Ok(v) => v, Err(e) => { o["status"] = json!("error"); o["reason"] = json!(e); o["tone"] = json!("bad"); return o } };
    o["status"] = v["status"].clone();
    o["warnings"] = v["warnings"].as_array().into_iter().flatten().take(MAX_WARNINGS).cloned().collect();
    if v["status"] != "computed" { o["reason"] = v["reason"].clone(); o["tone"] = json!("faint"); return o }
    let mut loads: Vec<Value> = v["loads"].as_array().cloned().unwrap_or_default();
    loads.sort_by(|a, b| b["drop_mv"].as_f64().unwrap_or(0.0).total_cmp(&a["drop_mv"].as_f64().unwrap_or(0.0)));
    o["drop_mv"] = loads.first().map_or(Value::Null, |l| l["drop_mv"].clone());
    o["worst"] = loads.first().map_or(Value::Null, |l| l["pad"].clone());
    o["loads"] = json!(loads);
    o["loss_w"] = v["loss_w"].clone();
    if !v["hot"].is_null() { o["hot"] = v["hot"].clone() }
    o["most_loaded"] = v["most_loaded"].clone();
    let m = &v["most_loaded"];
    let load = match (m["amps"].as_f64(), m["limit_amps"].as_f64()) { (Some(a), Some(l)) if l > 0.0 => a / l, _ => 0.0 };
    o["load"] = json!((load * 1000.0).round() / 1000.0);
    o["over"] = v["over_limit"].clone();
    o["tone"] = json!(if v["over_limit"].as_u64().unwrap_or(0) > 0 { "warn" } else { "" });
    o
}
/// A row lists its worst `n` loads and counts the others.
fn trim(r: &mut Value, n: usize) {
    let Some(l) = r["loads"].as_array_mut() else { return };
    let gone = l.len().saturating_sub(n); l.truncate(n);
    r["more_loads"] = json!(r["more_loads"].as_u64().unwrap_or(0) as usize + gone);
}
/// A row beside the same question's row on the other version: `was` its numbers (or why it has none), `was_mv` on each load, and `change`,
/// this version less the other, when both were worked out. `change.tone`: `warn` when something got worse and nothing better, `ok` the
/// other way round, "" when nothing moved or the two disagree.
fn beside(mut r: Value, old: &Value) -> Value {
    let mut was = json!({});
    for k in ["status", "reason", "drop_mv", "loss_w", "load", "over"] { if !old[k].is_null() { was[k] = old[k].clone() } }
    r["was"] = was;
    if r["status"] != "computed" || old["status"] != "computed" { return r }
    for l in r["loads"].as_array_mut().into_iter().flatten() {
        let then = old["loads"].as_array().into_iter().flatten().find(|o| o["pad"] == l["pad"]).map(|o| o["drop_mv"].clone());
        l["was_mv"] = then.unwrap_or_default();
    }
    let by = |k: &str| { let (a, b) = (r[k].as_f64().unwrap_or(0.0), old[k].as_f64().unwrap_or(0.0)); if (a - b).abs() <= SAME * a.abs().max(b.abs()) { 0.0 } else { copper::sig(a - b) } };
    let d = [by("drop_mv"), by("loss_w"), by("load")];
    let tone = match (d.iter().any(|x| *x > 0.0), d.iter().any(|x| *x < 0.0)) { (true, false) => "warn", (false, true) => "ok", _ => "" };
    r["change"] = json!({"drop_mv": d[0], "loss_w": d[1], "load": d[2], "tone": tone});
    r
}
/// The version compared with as the panel says it: how many nets got worse and better, and an error when its board cannot be read.
fn against(version: &Value, rows: &[Value], read: bool) -> Value {
    if version.is_null() { return Value::Null }
    let n = |t: &str| rows.iter().filter(|r| r["change"]["tone"] == t).count();
    let mut v = version.clone();
    v["worse"] = json!(n("warn")); v["better"] = json!(n("ok"));
    if !read { v["error"] = json!("the board could not be read in that version") }
    v
}
/// A part's row from `kicad_heat`'s answer to its question, or the error it gave. `tone`: `bad` when the part is gone from the board, `warn` when
/// the estimate (or the hot end of its range, or without one half as much resistance again) is over the limit, `faint` when a number is missing: `ask` then is the request to find it.
fn heat_row(q: &Value, r: &Result<Value, String>) -> Value {
    let mut o = q.clone();
    let v = match r { Ok(v) => v, Err(e) => { o["status"] = json!("error"); o["reason"] = json!(e); o["tone"] = json!("bad"); return o } };
    for k in ["status", "junction_c", "junction_range_c", "over_limit", "no_range"] { if !v[k].is_null() { o[k] = v[k].clone() } }
    let gone: Vec<&Value> = v["missing"].as_array().into_iter().flatten().collect();
    if !gone.is_empty() {
        let part = q["ref"].as_str().unwrap_or("");
        let find: Vec<String> = gone.iter().map(|m| format!("{} ({})", m["what"].as_str().unwrap_or(""), m["argument"].as_str().unwrap_or(""))).collect();
        o["missing"] = gone.iter().map(|m| m["id"].clone()).collect();
        o["ask"] = json!(format!("{part}'s temperature is not estimated yet in the Power panel. Missing: {}. Find it, or ask me instead of guessing, then ask kicad_heat about {part} again with every number: {q}.", find.join("; ")));
    }
    o["tone"] = json!(match (v["status"].as_str(), v["over_limit"].as_str()) { (Some("missing_data"), _) => "faint", (_, Some("yes" | "maybe")) => "warn", _ if v["no_range"]["over_limit"] == true => "warn", _ => "" });
    o
}
/// The parts' value: those gone from the board, then those over their limit, the hottest first, what lacks a number last. It takes at most half
/// of what the panel may publish; past that the last rows go (`more` counts them).
fn heat_data(mut rows: Vec<Value>) -> Value {
    let rank = |r: &Value| match (r["status"].as_str(), r["tone"].as_str()) { (Some("error"), _) => 0, (_, Some("warn")) => 1, (Some("estimated"), _) => 2, _ => 3 };
    rows.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b["junction_c"].as_f64().unwrap_or(0.0).total_cmp(&a["junction_c"].as_f64().unwrap_or(0.0))).then_with(|| a["ref"].as_str().cmp(&b["ref"].as_str())));
    let all = rows.len();
    loop {
        let v = json!({"ask": ASK_HEAT, "more": all - rows.len(), "rows": rows});
        if v.to_string().len() <= MAX_BYTES / 2 || rows.pop().is_none() { return v }
    }
}
/// The cases' value: the circuit as it should be first, the faults in the order they were asked. At most a third of what the panel may publish.
fn case_data(mut rows: Vec<Value>) -> Value {
    rows.sort_by_key(|r| r["base"] != true);
    let all = rows.len();
    loop {
        let v = json!({"ask": ASK_CASES, "ask_run": ASK_RUN, "ask_live": ASK_LIVE, "more": all - rows.len(), "rows": rows});
        if v.to_string().len() <= MAX_BYTES / 3 || rows.pop().is_none() { return v }
    }
}
/// The panel's value: what needs the person first (errors, then the most loaded nets), what was not worked out last. Past MAX_BYTES the
/// rows lose their warnings and all but the worst load, then the last rows go (`more` counts them).
fn data(board: &str, mut rows: Vec<Value>, parts: Vec<Value>, cases: Vec<Value>, versions: &[Value], against: &Value) -> Value {
    for r in &mut rows { trim(r, MAX_LOADS) }
    let rank = |r: &Value| match r["status"].as_str() { Some("error") => 0, Some("computed") => 1, _ => 2 };
    rows.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b["load"].as_f64().unwrap_or(0.0).total_cmp(&a["load"].as_f64().unwrap_or(0.0))).then_with(|| a["net"].as_str().cmp(&b["net"].as_str())));
    let bad = rows.iter().chain(&parts).any(|r| r["tone"] == "bad");
    let n = rows.iter().chain(&parts).filter(|r| r["tone"] == "bad" || r["tone"] == "warn").count();
    // a fault that takes parts past their limits is what a fault does; the circuit as it should be is not to
    let n = n + cases.iter().filter(|c| c["base"] == true && c["tone"] == "bad").count();
    let (all, heat, cases) = (rows.len(), heat_data(parts), case_data(cases));
    let make = |rows: &[Value]| json!({"heat": heat, "cases": cases, "badge": {"n": n, "tone": if bad { "bad" } else if n > 0 { "warn" } else { "" }}, "board": board, "ask": ASK, "more": all - rows.len(), "rows": rows, "versions": versions, "against": against});
    let mut v = make(&rows);
    if v.to_string().len() > MAX_BYTES {
        for r in &mut rows { r["warnings"] = json!([]); trim(r, 1) }
        v = make(&rows);
        while v.to_string().len() > MAX_BYTES && rows.pop().is_some() { v = make(&rows); }
    }
    v
}
/// What the panel offers first: a fault, the volts, the amps, the heat, and the board warming up. `state` `ready`: a press shows `case` or `net`
/// (neither: the whole board) by `kind`, and the rest is what it says of itself. `ask`: nothing to show yet, and a press sends the agent the
/// request `ask` names (`cases`, `heat`, or `nets`: the panel's own). `working`: it is being worked out. `kept`: the project's cases, whose parts can
/// be worked before their numbers are there.
fn starts(v: &Value, kept: &[Value]) -> Value {
    let cases = || v["cases"]["rows"].as_array().into_iter().flatten();
    let working = !v["cases"]["working"].is_null();
    // the fault that takes the most past its limit; the first of equals
    let fault = cases().filter(|c| c["base"] != true).fold(None, |best: Option<&Value>, c| match best { Some(b) if b["past"].as_u64() >= c["past"].as_u64() => best, _ => Some(c) });
    let fault = match fault {
        Some(c) => json!({"id": "fault", "state": "ready", "case": c["case"], "kind": "voltage", "past": c["past"], "tone": c["tone"]}),
        None if working => json!({"id": "fault", "state": "working"}),
        None => json!({"id": "fault", "state": "ask", "ask": "cases"}),
    };
    // the circuit as it should be, else the most loaded net
    let (base, net) = (cases().find(|c| c["base"] == true), v["rows"].as_array().into_iter().flatten().find(|r| r["status"] == "computed"));
    let map = |kind: &str| match (base, net) {
        (Some(c), _) => json!({"id": kind, "state": "ready", "case": c["case"], "kind": kind}),
        (_, Some(r)) => json!({"id": kind, "state": "ready", "net": r["net"], "kind": kind}),
        _ if working => json!({"id": kind, "state": "working"}),
        _ => json!({"id": kind, "state": "ask", "ask": "nets"}),
    };
    // the circuit at work: a case that ran, the healthy one first
    let ran = cases().filter(|c| c["run"].is_object()).min_by_key(|c| c["fault"].as_array().is_some_and(|f| !f.is_empty()));
    let run = match ran {
        Some(c) => json!({"id": "run", "state": "ready", "case": c["case"], "kind": "run", "seconds": c["run"]["seconds"]}),
        None if working => json!({"id": "run", "state": "working"}),
        None => json!({"id": "run", "state": "ask", "ask": "run"}),
    };
    // the parts a hand works: the healthy circuit first
    let act = match kept.iter().filter(|c| c["live"]["acts"].as_array().is_some_and(|a| !a.is_empty())).min_by_key(|c| c["fault"].as_array().is_some_and(|f| !f.is_empty())) {
        Some(c) => json!({"id": "live", "state": "ready", "case": c["case"], "kind": "live", "acts": c["live"]["acts"]}),
        None => json!({"id": "live", "state": "ask", "ask": "live"}),
    };
    let t = &v["thermal"];
    let hot = |id: &str, kind: &str| if t["status"] == "estimated" {
        let over = t["risks"].as_array().is_some_and(|r| !r.is_empty());
        json!({"id": id, "state": "ready", "kind": kind, "c": t["hottest_c"], "part": t["hottest_part"], "tone": if over { "warn" } else { "" }})
    } else { json!({"id": id, "state": "ask", "ask": "heat"}) };
    json!([act, run, fault, map("voltage"), map("current"), hot("heat", "temperature"), hot("film", "film")])
}
/// A question worked out: its row, and the net's maps as JSON text in the order of `Kind::ALL` (none when it has no number).
#[derive(Clone)]
struct Answered { net: String, row: Value, maps: Option<Arc<[String; 2]>>, /** where its loss heats the board */ spots: Arc<Vec<thermal::Spot>> }
/// The questions worked out, by their own text.
type Made = HashMap<String, Answered>;
/// Every question answered on one reading of the board, but those `had` already of this same board: a net through a plane takes seconds, and
/// one question added or dropped is not a reason to work out the others. None: the file is not a finished board (it is being saved).
fn answers(pcb: &str, asks: &[Value], had: &Made) -> Option<Made> {
    let mut made: Made = asks.iter().filter_map(|q| { let k = q.to_string(); had.get(&k).map(|a| (k, a.clone())) }).collect();
    let new: Vec<&Value> = asks.iter().filter(|q| !made.contains_key(&q.to_string())).collect();
    if new.is_empty() { return Some(made) }
    let b = extract::pcb(&std::fs::read(pcb).ok()?)?;
    made.extend(side_by_side(&new, |q| {
        let (mut maps, mut spots) = (None, Arc::default());
        let row = row(q, &copper::ask(q).and_then(|k| copper::mapped(&b, &k).map(|(r, field)| {
            maps = field.map(|f| { spots = Arc::new(f.spots(thermal::FINEST)); Arc::new(Kind::ALL.map(|kind| map::draw(&f, kind).to_string())) });
            copper::answer(&k, &r)
        })));
        (q.to_string(), Answered { net: q["net"].as_str().unwrap_or("").into(), row, maps, spots })
    }));
    Some(made)
}
/// Requests that wait for the panel's numbers now.
static WANTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Holds the panel's work back while a board is being prepared for the 3D view, for a minute at most, unless a request waits for it. Opening a
/// project works its whole panel out, looked at or not, on the processors that view needs.
fn give_way() {
    static SINCE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let busy = || crate::agents::sexcrandr::runtime::preparing() && WANTED.load(std::sync::atomic::Ordering::Relaxed) == 0;
    while held(&mut SINCE.lock().unwrap_or_else(|e| e.into_inner()), busy(), Duration::from_secs(60)) { std::thread::sleep(Duration::from_millis(40)) }
}
/// Whether the work still waits. `since`: when this wait began, for all the work that waits, so that a preparation that hangs costs `most` once.
fn held(since: &mut Option<std::time::Instant>, busy: bool, most: Duration) -> bool {
    if !busy { *since = None; return false }
    since.get_or_insert_with(std::time::Instant::now).elapsed() < most
}
/// `f` of each, a few at a time: a plane's mesh takes a core and some hundred megabytes.
const AT_ONCE: usize = 3;
fn side_by_side<T: Sync, R: Send>(of: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let on: Vec<_> = (0..AT_ONCE.min(of.len())).map(|_| s.spawn(|| {
            let mut mine = vec![];
            loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); let Some(x) = of.get(i) else { return mine }; give_way(); mine.push((i, f(x))) }
        })).collect();
        on.into_iter().flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    out.sort_by_key(|r| r.0);
    out.into_iter().map(|r| r.1).collect()
}
/// The parts' rows, and the whole board's temperature from the watts of the parts and of the nets (kicad/thermal.rs), which is not worked out
/// again when nothing it rests on changed. `sizes`: the parts', by their 3D models. None: the file is not a finished board.
fn temperatures(pcb: &str, parts: &[Value], nets: &Made, sizes: HashMap<String, thermal::bodies::Size>, had: Warm) -> Option<(Vec<Value>, Warm)> {
    let bytes = std::fs::read(pcb).ok()?;
    let b = extract::pcb(&bytes)?;
    let rows = parts.iter().map(|q| heat_row(q, &heat::ask(q).and_then(|k| heat::answer(&b, &k)))).collect();
    let mut keys: Vec<&String> = nets.keys().collect();
    keys.sort();
    let of = json!([parts.iter().map(|q| json!([q["ref"], q["watts"], q["ambient_c"], q["limit_c"]])).collect::<Vec<_>>(), keys, told(&sizes)]).to_string();
    if had.of == of { return Some((rows, had)) }
    give_way();
    let mut ask = thermal::Ask { ambient_c: parts.iter().filter_map(|q| q["ambient_c"].as_f64()).reduce(f64::max), sizes, ..Default::default() };
    for q in parts {
        let name = q["ref"].as_str().unwrap_or("").to_string();
        if let Some(l) = q["limit_c"].as_f64() { ask.limits.push((name.clone(), l)) }
        match q["watts"].as_f64() { Some(w) => ask.parts.push((name, w)), None => ask.left_out.push(name) }
    }
    for k in keys { let a = &nets[k]; if a.maps.is_some() { ask.copper.extend(a.spots.iter().copied()) } else { ask.left_out.push(a.net.clone()) } }
    let (mut row, map) = thermal::answer(&bytes, &b, &ask);
    // the film says which answer it is of: asking for it can make a new one, by the sizes the 3D view has found by then
    if map.is_some() { row["id"] = json!(ks::digest(&row.to_string())) }
    Some((rows, Warm { of, row, map: map.map(|m| Arc::new(m.to_string())), ask: Arc::new(ask), films: HashMap::new() }))
}

/// The cases worked out on a board, by what they rest on; those `had` of the same board are not worked out again.
type Cases = HashMap<String, Arc<cases::Solved>>;
fn case_key(c: &Value) -> String { json!([c["nets"], c["pads"]]).to_string() }
/// The rows of the cases, each against the first one without a fault. `sch`: the schematics as they are now. None: the file is not a finished board.
fn case_rows(pcb: &str, kept: &[Value], sch: &str, had: &Cases) -> Option<(Vec<Value>, Cases)> {
    let mut made: Cases = kept.iter().filter_map(|c| { let k = case_key(c); had.get(&k).map(|s| (k, s.clone())) }).collect();
    let mut new: Vec<(String, &Value)> = kept.iter().map(|c| (case_key(c), c)).filter(|c| !made.contains_key(&c.0)).collect();
    new.sort_by(|a, b| a.0.cmp(&b.0)); new.dedup_by(|a, b| a.0 == b.0);
    if !new.is_empty() {
        // each meshes the ground plane anew
        let b = extract::pcb(&std::fs::read(pcb).ok()?)?;
        made.extend(side_by_side(&new, |c| (c.0.clone(), Arc::new(cases::solve_with(&b, c.1, &Default::default(), give_way)))));
    }
    let base = kept.iter().find(|c| c["fault"].as_array().is_none_or(|f| f.is_empty()));
    Some((kept.iter().map(|c| cases::row(c, &made[&case_key(c)], base, c["sch"] != sch)).collect(), made))
}

/// What to do about what the panel shows (advice.rs). The heat is that of the circuit as it should be when a case has it, else of the watts asked
/// about. None: the file is not a finished board.
fn advised(pcb: &str, nets: &[Value], rows: &[Value], warm: &Warm, kept: &[Value], made: &Cases) -> Option<Value> {
    give_way();
    let bytes = std::fs::read(pcb).ok()?;
    let b = extract::pcb(&bytes)?;
    let base = kept.iter().find(|c| c["fault"].as_array().is_none_or(|f| f.is_empty())).filter(|c| rows.iter().any(|r| r["case"] == c["case"] && r["stale"] != true));
    let ask = match base.and_then(|c| Some((c, made.get(&case_key(c))?))) {
        Some((c, m)) => { let (parts, copper) = cases::heat(c, m); let a = &warm.ask; thermal::Ask { ambient_c: a.ambient_c, parts, copper, left_out: vec![], limits: a.limits.clone(), sizes: a.sizes.clone() } }
        None => { let a = &warm.ask; thermal::Ask { ambient_c: a.ambient_c, parts: a.parts.clone(), copper: a.copper.clone(), left_out: vec![], limits: a.limits.clone(), sizes: a.sizes.clone() } }
    };
    let heat = thermal::advice::advise(&bytes, &b, &ask).unwrap_or_else(|e| { eprintln!("power: the heat's advice: {e}"); vec![] });
    Some(super::advice::rows(&b, nets, rows, heat))
}
/// The sizes as text, in order: what the temperature was worked out with.
fn told(sizes: &HashMap<String, thermal::bodies::Size>) -> String { let mut v: Vec<String> = sizes.iter().map(|(r, s)| format!("{r} {:.2} {:.2} {:.2} {:.1}", s.sides.0, s.sides.1, s.high, s.volume)).collect(); v.sort(); v.join(",") }
/// What the film of a run is of: the board as it stands and the case. Not the temperature, which is worked out anew as the parts' models are read.
fn run_of(stamp: &impl std::fmt::Debug, case: &Value) -> Value { json!(ks::digest(&format!("{stamp:?} {case}"))) }
/// A case that ran, played on the board (cases_run::film), as JSON text; kept until the board or the cases change.
fn run_film(pro: &str, case: &str, kind: Kind) -> Result<Arc<String>, String> {
    type Last = Option<((String, String), Arc<String>)>;
    static LAST: Mutex<Last> = Mutex::new(None); // one at a time: a second press waits for the first and finds it done
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let w = worked().lock().unwrap().get(pro).cloned().ok_or("the cases are not worked out")?;
    let c = w.kept.iter().find(|c| c["case"] == case).ok_or_else(|| format!("{case} is not one of the project's cases"))?;
    let (pcb, stamp) = board(pro);
    let key = (pro.to_string(), ks::digest(&format!("{stamp:?} {} {c}", kind.name())));
    if let Some((_, f)) = last.as_ref().filter(|l| l.0 == key) { return Ok(f.clone()) }
    let b = std::fs::read(&pcb).ok().and_then(|t| extract::pcb(&t)).ok_or("the board is being saved")?;
    let mut v = cases_run::film(&b, c, kind)?;
    v["of"] = run_of(&stamp, c);
    let text = Arc::new(v.to_string());
    *last = Some((key, text.clone()));
    Ok(text)
}
/// A case to be worked by hand, and its picture (cases_run::live). It does not wait for the panel: with none of its numbers yet, the copper of
/// this case alone is worked out, and not the ground's, which is not painted.
fn live_case(home: &Path, pro: &str, case: &str) -> Result<(Value, Value), String> {
    let kept = load(home, pro, Of::Cases);
    let c = kept.iter().find(|c| c["case"] == case).ok_or_else(|| format!("{case} is not one of the project's cases"))?;
    let (pcb, stamp) = board(pro);
    let b = std::fs::read(pcb).ok().and_then(|t| extract::pcb(&t)).ok_or("the board is being saved")?;
    let made = worked().lock().unwrap().get(pro).filter(|w| w.stamp == stamp).and_then(|w| w.cases.get(&case_key(c)).cloned());
    let made = made.unwrap_or_else(|| Arc::new(cases::solve_but(&b, c, &cases_run::ground(c))));
    Ok((c.clone(), cases_run::live(&b, c, &made)?))
}
/// How the board of the last temperature warms (thermal::film), as JSON text. A model converted since then makes `publish` work the temperature
/// out anew, and this with it. `case`: the same board and the same air, with the watts of a simulated case in place of the ones asked about.
fn film(pro: &str, case: &str) -> Result<Arc<String>, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let none = "the board's temperature is not worked out";
    let w = worked().lock().unwrap().get(pro).cloned().ok_or(none)?;
    if w.warm.map.is_none() { return Err(none.into()) }
    let of = if case.is_empty() { None } else {
        let c = w.kept.iter().find(|c| c["case"] == case).ok_or_else(|| format!("{case} is not one of the project's cases"))?;
        Some((c, w.cases.get(&case_key(c)).ok_or_else(|| format!("{case} is not worked out"))?))
    };
    let key = of.map(|(c, _)| case_key(c)).unwrap_or_default();
    if let Some(f) = w.warm.films.get(&key) { return Ok(f.clone()) }
    let ask = match of {
        None => w.warm.ask.clone(),
        Some((c, made)) => {
            let (parts, copper) = cases::heat(c, made);
            let ask = &w.warm.ask;
            Arc::new(thermal::Ask { ambient_c: ask.ambient_c, parts, copper, left_out: vec![], limits: ask.limits.clone(), sizes: ask.sizes.clone() })
        }
    };
    let (pcb, stamp) = board(pro);
    let bytes = std::fs::read(&pcb).map_err(|e| e.to_string())?;
    let b = extract::pcb(&bytes).ok_or("the board is being saved")?;
    let mut v = thermal::film(&bytes, &b, &ask)?;
    if let Some((c, _)) = of { v["case"] = json!(case); if c["run"]["watts"].is_object() { v["mean_of"] = c["run"]["at"].as_array().and_then(|a| a.last()).cloned().unwrap_or_default() } }
    v["of"] = w.warm.row["id"].clone();
    let text = Arc::new(v.to_string());
    if stamp == w.stamp {
        if let Some(now) = worked().lock().unwrap().get_mut(pro).filter(|n| n.stamp == w.stamp && n.warm.of == w.warm.of) { now.warm.films.insert(key, text.clone()); }
    }
    Ok(text)
}

// ---- the board's versions

/// A commit id in full, so no option and no other name reaches git.
fn is_rev(s: &str) -> bool { matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()) }
/// `git log`'s lines (id, seconds, subject, tabs between) as versions; any other line is git's own words.
fn read_versions(log: &str) -> Vec<Value> {
    log.lines().filter_map(|l| {
        let mut p = l.splitn(3, '\t');
        let (rev, at, label) = (p.next()?, p.next()?.parse::<u64>().ok()?, p.next()?);
        is_rev(rev).then(|| json!({"rev": rev, "at": at, "label": label.chars().take(MAX_LABEL).collect::<String>()}))
    }).collect()
}
fn split(pcb: &str) -> Option<(&str, &str)> { let p = Path::new(pcb); Some((p.parent()?.to_str()?, p.file_name()?.to_str()?)) }
/// The commits that changed the board and still have it, newest first; none outside a git repository.
async fn versions(pcb: &str) -> Vec<Value> {
    let Some((dir, name)) = split(pcb) else { return vec![] };
    let r = git::run_ro(dir, &["--literal-pathspecs", "log", "--no-show-signature", "--diff-filter=ACMRT", &format!("-n{MAX_VERSIONS}"), "--format=%H%x09%ct%x09%s", "--", name]).await;
    if r.code == 0 { read_versions(&r.out) } else { vec![] }
}
/// The board's bytes as a commit has it.
async fn board_at(pcb: &str, rev: &str) -> Option<Vec<u8>> {
    let (dir, name) = split(pcb).filter(|_| is_rev(rev))?;
    let r = git::run_ro(dir, &["rev-parse", "--absolute-git-dir", "--show-prefix"]).await;
    let mut l = r.out.lines();
    let (gitdir, prefix) = (l.next().filter(|_| r.code == 0)?, l.next().unwrap_or(""));
    git::show(gitdir, &format!("{rev}:{prefix}{name}")).await
}

/// The nets' answers on the version compared with, by their questions: a commit's board never changes, so each is worked out once.
#[derive(Clone, Default)]
struct Then { rev: String, rows: HashMap<String, Value> }
/// `had` with the questions it lacks answered on `bytes`, and those no longer asked dropped. None: that board cannot be read.
fn then(had: Then, rev: &str, bytes: Option<Vec<u8>>, asks: &[Value]) -> Option<Then> {
    let mut rows = if had.rev == rev { had.rows } else { HashMap::new() };
    let new: Vec<&Value> = asks.iter().filter(|q| !rows.contains_key(&q.to_string())).collect();
    if !new.is_empty() || had.rev != rev {
        let b = extract::pcb(&bytes?)?;
        rows.extend(side_by_side(&new, |q| (q.to_string(), row(q, &copper::ask(q).and_then(|k| copper::drop(&b, &k).map(|r| copper::answer(&k, &r)))))));
    }
    let now: Vec<String> = asks.iter().map(Value::to_string).collect();
    rows.retain(|k, _| now.contains(k));
    Some(Then { rev: rev.into(), rows })
}

// ---- publishing

#[derive(Clone, Default)]
struct Shown { at: u64, seen: String, done: String }
/// The projects a client shows: when, the board's stamp at the last look, and the stamp and questions last published.
static SHOWN: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
fn shown() -> &'static Mutex<HashMap<String, Shown>> { SHOWN.get_or_init(Default::default) }
/// Each project's questions as last worked out, and the stamp of the board they are of: the maps are made with the rows, so a press draws one at once.
#[derive(Clone, Default)]
struct Worked { /** what all of it is of, but the advice; empty while the cases are to come */ of: String, stamp: String, made: Made, warm: Warm, kept: Vec<Value>, cases: Cases, then: Then, /** what to do about it all, and what it rests on; none while it is only known to be wanted */ advice: Option<(String, Option<Value>)>, /** the nets have been published */ begun: bool }
/// The board's temperature as last worked out: what it was worked out from, what the panel says of it, and its map as JSON text.
#[derive(Clone, Default)]
struct Warm { of: String, row: Value, map: Option<Arc<String>>, ask: Arc<thermal::Ask>, /** how it warms, once asked for: the board's own, and in a case by what the case rests on */ films: HashMap<String, Arc<String>> }
fn worked() -> &'static Mutex<HashMap<String, Worked>> { static MADE: OnceLock<Mutex<HashMap<String, Worked>>> = OnceLock::new(); MADE.get_or_init(Default::default) }
fn show(pro: &str) { shown().lock().unwrap().entry(pro.to_string()).or_default().at = crate::hub::now_ms() }

/// The board of a project, and its stamp ("" when it has none).
fn board(pro: &str) -> (String, String) {
    let pcb = xprobe::files_of(pro).map(|f| f.pcb).unwrap_or_default();
    let stamp = std::fs::metadata(&pcb).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    if stamp.is_empty() { (String::new(), stamp) } else { (pcb, stamp) }
}
/// The schematics beside a project: their size and time, or (`read`) a digest of what they say.
fn schematics(pro: &str, read: bool) -> String {
    let mut all: Vec<PathBuf> = Path::new(pro).parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "kicad_sch")).collect();
    all.sort();
    if read { return ks::digest(&all.iter().filter_map(|p| std::fs::read(p).ok()).map(|t| String::from_utf8_lossy(&t).into_owned()).collect::<String>()) }
    all.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| format!("{}:{:?},", m.len(), m.modified().ok())).collect()
}
/// The board's stamp, and the schematics' after it; "" without a board.
fn stamps(pro: &str) -> (String, String, String) {
    let (pcb, stamp) = board(pro);
    let all = if stamp.is_empty() { String::new() } else { format!("{stamp}/{}", schematics(pro, false)) };
    (pcb, stamp, all)
}
/// Has the parts' models converted, which say the parts' sizes, before a film is worked out with them: the film opens the 3D view, and the
/// sizes that view would find later would make the temperature, and the film with it, be worked out all over again. A model on its way already
/// is waited for. After `PATIENCE` the film goes on with the sizes there are, and the rest are converted meanwhile.
async fn sized(hub: &Arc<Hub>, pro: &str) {
    const PATIENCE: Duration = Duration::from_secs(120);
    let (p, cli, home) = (pro.to_string(), super::ipc::runtime(hub).await.cli, hub.cfg.home.clone());
    let all = move || async move {
        let _ = tokio::task::spawn_blocking(move || {
            let (pcb, _) = board(&p);
            let Ok(bytes) = std::fs::read(&pcb) else { return };
            if let Err(e) = pcb3d::stream::converted(Default::default(), &bytes, &pcb, &cli, &super::stepglb::machine(&home), &pcb3d::models::Cache::standard(), &Default::default()) { eprintln!("power: the parts' models: {e}") }
        }).await;
    };
    let _ = tokio::time::timeout(PATIENCE, reach::apart(super::canonical::folder_of(pro), all)).await;
}
/// Works the panel out and publishes it, unless what is published already is of this board and these questions. One at a time: a board is
/// read whole, and a second look then finds the first one's answer.
async fn publish(hub: &Arc<Hub>, pro: &str) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let was = shown().lock().unwrap().get(pro).map(|s| s.done.clone()).unwrap_or_default();
    let (home, p) = (hub.cfg.home.clone(), pro.to_string());
    let cli = super::ipc::runtime(hub).await.cli;
    loop {
        let (home, p, cli, was) = (home.clone(), p.clone(), cli.clone(), was.clone());
        let made = reach::apart(super::canonical::folder_of(pro), move || work(home, p, cli, was)).await;
        let Ok(Some((now, v))) = made else { return };
        let whole = v["cases"]["working"].is_null() && v["advice"]["working"].is_null();
        if mgmt::publish(hub, "power", pro, v).await && whole { if let Some(s) = shown().lock().unwrap().get_mut(pro) { s.done = now } }
        if whole { return }
    }
}
/// Has the panel worked out as far as a request needs: the nets, the temperature and the cases as they are asked for now. Not the advice, which
/// takes longer than all of them: the panel gets it when it is done.
async fn answered(hub: &Arc<Hub>, pro: &str) {
    struct Waits;
    impl Drop for Waits { fn drop(&mut self) { WANTED.fetch_sub(1, std::sync::atomic::Ordering::Relaxed); } }
    WANTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _waits = Waits;
    show(pro);
    let (home, p, cli) = (hub.cfg.home.clone(), pro.to_string(), super::ipc::runtime(hub).await.cli);
    let Ok(now) = reach::apart(super::canonical::folder_of(pro), move || async move { asked(home, p, cli).await.now }).await else { return };
    let out = || worked().lock().unwrap().get(pro).is_some_and(|w| w.of == now);
    if out() { return }
    let (h, p) = (hub.clone(), pro.to_string());
    let all = tokio::spawn(async move { publish(&h, &p).await });
    while !all.is_finished() && !out() { tokio::time::sleep(Duration::from_millis(20)).await }
}
/// What the panel is asked for, as the board and the project's file stand, and what an answer to all that is of (`now`).
struct Asked { pcb: String, stamp: String, asks: Vec<Value>, parts: Vec<Value>, kept: Vec<Value>, version: Value, past: Vec<Value>, sizes: HashMap<String, thermal::bodies::Size>, had: Worked, now: String }
async fn asked(home: PathBuf, pro: String, cli: String) -> Asked {
    let (h, p) = (home.clone(), pro.clone());
    let (all, (pcb, stamp, stamps)) = reach::blocking(move || (all_kept(&h, &p), stamps(&p))).await;
    let list = |of: Of| all[of.list()].as_array().cloned().unwrap_or_default();
    let (asks, parts, kept, version) = (list(Of::Nets), list(Of::Parts), list(Of::Cases), all["against"].clone());
    let past = if pcb.is_empty() { vec![] } else { versions(&pcb).await };
    let (p, at, c, any) = (pro.clone(), pcb.clone(), cli, !parts.is_empty() && !pcb.is_empty());
    // the 3D view converts the parts' models by and by: each says a part's size once it is there
    let (sizes, more) = reach::blocking(move || {
        let (Some(b), cache) = (any.then(|| std::fs::read(&at).ok()).flatten(), pcb3d::models::Cache::standard()) else { return Default::default() };
        (pcb3d::stream::sizes(&b, &at, &c, &cache).unwrap_or_default(), pcb3d::stream::waiting(&b, &at, &c, &cache).is_ok_and(|n| n > 0))
    }).await;
    let had = worked().lock().unwrap().get(&p).cloned().unwrap_or_default();
    // while more are to come, the temperature that is out stays: it is worked out anew once, with all of them
    let sizes = if more && had.stamp == stamp && had.warm.map.is_some() { had.warm.ask.sizes.clone() } else { sizes };
    let now = format!("{stamps}|{}", json!([asks, parts, kept, told(&sizes), version, past]));
    Asked { pcb, stamp, asks, parts, kept, version, past, sizes, had, now }
}
/// What `publish` publishes and what it is of; None when that is out already (`was`) or the board is being saved. The first time, the nets and
/// the parts come before the cases, which take far longer: `cases.working` says how many are to come, and the next call works them out. What to do
/// about it all comes last, in a call of its own (`advice.working`): it works the board's heat out several times over.
async fn work(home: PathBuf, pro: String, cli: String, was: String) -> Option<(String, Value)> {
    let Asked { pcb, stamp, asks, parts, kept, version, past, sizes, had, now } = asked(home, pro.clone(), cli).await;
    let p = pro;
    if now == was { return None }
    let rev = version["rev"].as_str().unwrap_or("").to_string();
    let lacks = had.then.rev != rev || asks.iter().any(|q| !had.then.rows.contains_key(&q.to_string()));
    let before = if rev.is_empty() || pcb.is_empty() || !lacks { None } else { board_at(&pcb, &rev).await };
    reach::blocking(move || {
        let (old, had) = (had.then.clone(), if had.stamp == stamp { had } else { Worked { begun: had.begun, ..Default::default() } });
        let made = if asks.is_empty() || pcb.is_empty() { Made::new() } else { answers(&pcb, &asks, &had.made)? };
        let (hot, warm) = if (asks.is_empty() && parts.is_empty()) || pcb.is_empty() { Default::default() } else { temperatures(&pcb, &parts, &made, sizes, had.warm)? };
        let later = !kept.is_empty() && !pcb.is_empty() && !had.begun && !asks.is_empty();
        let (sims, cases) = if kept.is_empty() || pcb.is_empty() || later { Default::default() } else { case_rows(&pcb, &kept, &schematics(&p, true), &had.cases)? };
        let old = if rev.is_empty() || pcb.is_empty() { None } else { then(old, &rev, before, &asks) };
        let rows: Vec<Value> = made.iter().map(|(k, a)| match old.as_ref().and_then(|o| o.rows.get(k)) { Some(o) => beside(a.row.clone(), o), None => a.row.clone() }).collect();
        let against = if pcb.is_empty() { Value::Null } else { against(&version, &rows, old.is_some()) };
        let mut v = data(&pcb, rows, hot, sims, &past, &against);
        v["thermal"] = warm.row.clone();
        // with the air's temperature known, a case can be seen warming too
        if warm.map.is_some() { for r in v["cases"]["rows"].as_array_mut().into_iter().flatten() { if r["parts"].as_array().is_some_and(|p| p.iter().any(|p| p["watts"].as_f64() > Some(1e-6))) { r["film"] = json!(true) } } }
        let base = v["cases"]["rows"].as_array().into_iter().flatten().find(|r| r["base"] == true).and_then(|r| r["case"].as_str()).map(String::from);
        for r in v["cases"]["rows"].as_array_mut().into_iter().flatten() { r["steps"] = cases::steps(r, base.as_deref()); }
        for r in v["cases"]["rows"].as_array_mut().into_iter().flatten() { if r["run"].is_object() { if let Some(c) = kept.iter().find(|c| c["case"] == r["case"]) { r["run"]["of"] = run_of(&stamp, c); } } }
        if later { v["cases"]["working"] = json!(kept.len()) }
        if !pcb.is_empty() { v["starts"] = starts(&v, &kept) }
        let rows = |k: &str| v[k]["rows"].as_array().cloned().unwrap_or_default();
        let (nets, sim) = (v["rows"].as_array().cloned().unwrap_or_default(), rows("cases"));
        let advice = if pcb.is_empty() || later || nets.is_empty() && sim.is_empty() && warm.map.is_none() { None } else {
            let rest = ks::digest(&json!([nets, sim, warm.of]).to_string());
            match had.advice {
                Some((of, Some(a))) if of == rest => Some((rest, Some(a))),
                Some((of, None)) if of == rest => { let a = advised(&pcb, &nets, &sim, &warm, &kept, &cases)?; Some((rest, Some(a))) }
                _ => Some((rest, None)),
            }
        };
        if let Some((_, a)) = &advice { v["advice"] = a.clone().unwrap_or_else(|| json!({"working": true})) }
        let (mut all, mut warm) = (worked().lock().unwrap(), warm);
        // a film asked for while the advice was worked out stays
        if let Some(w) = all.get(&p).filter(|w| w.stamp == stamp && w.warm.of == warm.of) { for (k, f) in &w.warm.films { warm.films.entry(k.clone()).or_insert_with(|| f.clone()); } }
        all.insert(p, Worked { of: if later { String::new() } else { now.clone() }, stamp, made, advice, warm, kept: if later { vec![] } else { kept }, cases, then: old.unwrap_or_default(), begun: true });
        Some((now, v))
    }).await
}
/// Whether a look finds a board that has changed since it was published and has rested since the look before.
fn due(s: &mut Shown, stamp: &str) -> bool {
    let rested = s.seen == stamp;
    s.seen = stamp.to_string();
    rested && !stamp.is_empty() && !s.done.starts_with(&format!("{stamp}|"))
}

pub struct PowerPanel;
impl mgmt::Panel for PowerPanel {
    fn id(&self) -> &'static str { "power" }
    fn label(&self) -> &'static str { "Power" }
    fn watch(&self, hub: &Arc<Hub>, project: &str) {
        show(project);
        let (h, p) = (hub.clone(), project.to_string());
        tokio::spawn(async move { publish(&h, &p).await });
    }
}

pub fn start(hub: &Arc<Hub>) {
    mgmt::register(Arc::new(PowerPanel));
    hub.register_rpc(Arc::new(PowerRpc));
    let hub = Arc::downgrade(hub);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(LOOK).await;
            let Some(hub) = hub.upgrade() else { return };
            let now = crate::hub::now_ms();
            let pros: Vec<String> = { let mut m = shown().lock().unwrap(); m.retain(|_, s| now.saturating_sub(s.at) < WATCH_MS); worked().lock().unwrap().retain(|p, _| m.contains_key(p)); m.keys().cloned().collect() };
            for pro in pros {
                let p = pro.clone();
                let Ok(Ok((.., stamp))) = reach::apart(super::canonical::folder_of(&pro), move || async move { tokio::task::spawn_blocking(move || stamps(&p)).await }).await else { continue };
                if shown().lock().unwrap().get_mut(&pro).is_some_and(|s| due(s, &stamp)) { publish(&hub, &pro).await }
            }
        }
    });
}

// ---- the tool and the requests

/// The project whose panel a board's question belongs to: one this hub knows, whose board it is.
async fn project_of(hub: &Arc<Hub>, path: &str) -> Option<String> {
    let pro = embed::resolve_pro_apart(path).await.ok()?;
    let dir = Path::new(&pro).parent()?.to_str()?.to_string();
    if !super::known_root(hub, &dir, "").await { return None }
    let (p, pcb) = (pro.clone(), super::canonical::route(path));
    tokio::task::spawn_blocking(move || board(&p).0 == pcb).await.ok()?.then_some(pro)
}
/// Keeps a question the tool has just answered, `path` its board, and says so in the answer.
async fn remember(hub: &Arc<Hub>, path: &str, of: Of, q: Value, v: &mut Value) {
    let Some(pro) = project_of(hub, path).await else { return };
    let (home, p) = (hub.cfg.home.clone(), pro.clone());
    match tokio::task::spawn_blocking(move || change(&home, &p, of, |asks| keep(of, asks, &q))).await {
        Ok(Ok(())) => { v["panel"] = json!("kept in the Power panel"); let h = hub.clone(); tokio::spawn(async move { publish(&h, &pro).await }); }
        Ok(Err(e)) => v["panel"] = json!(e),
        Err(_) => {}
    }
}
/// The MCP tool `kicad_copper`: its answer, and the question kept for the panel unless `keep` is false or it had no answer.
pub async fn tool(hub: &Arc<Hub>, a: &Value) -> (bool, Value) {
    let (ok, mut v) = copper::tool(a).await;
    if !ok || a["keep"] == false || crate::copy::on() { return (ok, v) }
    if let Ok(q) = copper::ask(a) { remember(hub, a["path"].as_str().unwrap_or(""), Of::Nets, kept(&q), &mut v).await }
    (ok, v)
}
/// The MCP tool `kicad_heat`, kept in the same way; a question with a number missing is kept too, so that the panel says which.
pub async fn heat_tool(hub: &Arc<Hub>, a: &Value) -> (bool, Value) {
    let (ok, mut v) = heat::tool(a).await;
    if !ok || a["keep"] == false || crate::copy::on() { return (ok, v) }
    if let Ok(q) = heat::ask(a) { remember(hub, a["path"].as_str().unwrap_or(""), Of::Parts, heat::kept(&q), &mut v).await }
    (ok, v)
}
/// Keeps the cases a `kicad_sim` call worked out, `pro` its project; the answer says of each what the simulation found, and the panel has the rest.
pub async fn remember_cases(hub: &Arc<Hub>, pro: &str, v: &mut Value) {
    let Some(done) = v["results"].as_array_mut() else { return };
    let mut new = vec![];
    for r in done.iter_mut().filter(|r| r["case"].is_object()) {
        let c = r["case"].take();
        let mut row = cases::row(&c, &Default::default(), None, false);
        for k in ["base", "copper", "copper_over", "left_out", "past", "stale", "tone", "more", "note"] { if let Some(o) = row.as_object_mut() { o.remove(k); } }
        r["case"] = row;
        new.push(c);
    }
    if new.is_empty() || crate::copy::on() { return }
    let dir = Path::new(pro).parent().and_then(|p| p.to_str()).unwrap_or("").to_string();
    if !super::known_root(hub, &dir, "").await { return }
    let (home, p) = (hub.cfg.home.clone(), pro.to_string());
    let said = match tokio::task::spawn_blocking(move || {
        let sch = schematics(&p, true);
        change(&home, &p, Of::Cases, |mut all| { for mut c in new { c["sch"] = json!(sch); all = keep(Of::Cases, all, &c) } all })
    }).await { Ok(Ok(())) => json!("the cases are on the board, in the Power panel"), Ok(Err(e)) => json!(e), Err(_) => return };
    v["panel"] = said;
    let (h, p) = (hub.clone(), pro.to_string());
    tokio::spawn(async move { publish(&h, &p).await });
}

const COPY: &str = "a hub on a copied log (BACKPLANE_COPY=1) does not control GUI KiCad or change the panel";
async fn request(hub: &Arc<Hub>, method: &str, p: &Value) -> Result<Value, String> {
    let pro = embed::resolve_pro_apart(p["project"].as_str().unwrap_or("")).await?;
    let dir = Path::new(&pro).parent().and_then(|p| p.to_str()).unwrap_or("").to_string();
    if !super::known_root(hub, &dir, "").await { return Err("not in a project this hub knows".into()) }
    let named = |of: Of| p[of.name()].as_str().filter(|n| !n.is_empty()).map(|n| (of, n.to_string()));
    if method == "mgmt.power.map" {
        // `net` is left out for the temperature, which is the whole board's
        let (net, kind) = (p["net"].as_str().unwrap_or(""), p["kind"].as_str().unwrap_or(""));
        answered(hub, &pro).await;
        if let Some(name) = p["case"].as_str().filter(|n| !n.is_empty()) {
            // what a hand can touch is the volts with the parts judged by how the case warms
            let touch = kind == "touch";
            let kind = Kind::of(if touch { "voltage" } else { kind }).ok_or("a case's map is of voltage or current")?;
            if touch { sized(hub, &pro).await; answered(hub, &pro).await }
            let (kept, made) = worked().lock().unwrap().get(&pro).map(|w| (w.kept.clone(), w.cases.clone())).unwrap_or_default();
            let (n, at) = (name.to_string(), pro.clone());
            let v = tokio::task::spawn_blocking(move || {
                let all: Vec<_> = kept.iter().filter_map(|c| Some((c, made.get(&case_key(c))?.clone()))).collect();
                let mut v = cases::draw(&all, &n, kind)?;
                if touch {
                    let film: Value = match film(&at, &n) { Ok(f) => serde_json::from_str(&f).ok()?, Err(e) => return Some(json!({"error": e})) };
                    let mut v = cases::touch(all.iter().find(|c| c.0["case"] == n.as_str())?.0, v, &film);
                    v["kind"] = json!("touch");
                    return Some(v)
                }
                // the schematic's own maps go with it, unless it has changed since: the wires would no longer be those simulated
                let now = schematics(&at, true);
                let of: Vec<&Value> = kept.iter().filter(|c| c["sch"] == now).collect();
                let sheets = xprobe::files_of(&at).map(|f| cases_sheet::sheets(Path::new(&f.sch))).unwrap_or_default();
                v["sheets"] = json!(cases_sheet::draw(&sheets, &of, &n, kind));
                Some(v)
            }).await.map_err(|e| e.to_string())?;
            let mut v = v.ok_or_else(|| format!("{name} has no map: its copper is not worked out"))?;
            if let Some(e) = v["error"].as_str() { return Err(e.into()) }
            v["project"] = p["project"].clone();
            return Ok(v)
        }
        // nothing to do when the board and the questions are those published
        let text = {
            let all = worked().lock().unwrap();
            let w = all.get(&pro);
            if kind == thermal::KIND { w.and_then(|w| w.warm.map.as_ref()).map(|m| m.to_string()).ok_or("the board's temperature is not worked out")? } else {
                let kind = Kind::of(kind).ok_or("kind is voltage, current or temperature")?;
                w.and_then(|w| w.made.values().find(|a| a.net == net)).and_then(|a| a.maps.as_ref()).map(|m| m[kind as usize].clone()).ok_or_else(|| format!("{net} has no map: its copper is not worked out"))?
            }
        };
        let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        v["project"] = p["project"].clone(); v["net"] = json!(net);
        return Ok(v)
    }
    if method == "mgmt.power.run" {
        answered(hub, &pro).await;
        let kind = Kind::of(p["kind"].as_str().unwrap_or("voltage")).ok_or("a run is of voltage or current")?;
        let (q, case) = (pro.clone(), p["case"].as_str().unwrap_or("").to_string());
        let text = reach::apart(super::canonical::folder_of(&pro), move || async move { tokio::task::spawn_blocking(move || run_film(&q, &case, kind)).await.map_err(|e| e.to_string())? }).await.map_err(|_| "the board's folder does not answer")??;
        let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        v["project"] = p["project"].clone();
        return Ok(v)
    }
    if method == "mgmt.power.live" {
        let begins = p["do"] == "start";
        if begins { show(&pro) }
        // (which KiCad is in use is asked once, when it starts)
        let kicad = if begins { super::ipc::runtime(hub).await.root } else { String::new() };
        let (home, q, name) = (hub.cfg.home.clone(), pro.clone(), p["case"].as_str().unwrap_or("").to_string());
        let mut v = super::livesim::request(&pro, p, move || live_case(&home, &q, &name), kicad).await?;
        if begins { v["project"] = p["project"].clone() }
        return Ok(v)
    }
    if method == "mgmt.power.film" {
        show(&pro); sized(hub, &pro).await; answered(hub, &pro).await;
        let (q, case) = (pro.clone(), p["case"].as_str().unwrap_or("").to_string());
        let text = reach::apart(super::canonical::folder_of(&pro), move || async move { tokio::task::spawn_blocking(move || film(&q, &case)).await.map_err(|e| e.to_string())? }).await.map_err(|_| "the board's folder does not answer")??;
        let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        v["project"] = p["project"].clone();
        return Ok(v)
    }
    if method == "mgmt.power.compare" {
        if crate::copy::on() { return Err(COPY.into()) }
        let rev = p["rev"].as_str().ok_or("rev is missing (\"\" to stop comparing)")?.to_string();
        let q = pro.clone();
        let version = if rev.is_empty() { Value::Null } else {
            let list = reach::apart(super::canonical::folder_of(&pro), move || async move { let pcb = reach::blocking(move || board(&q).0).await; versions(&pcb).await }).await.map_err(|_| "the project's folder does not answer")?;
            list.into_iter().find(|v| v["rev"] == rev.as_str()).ok_or("not one of the board's versions")?
        };
        let (home, q) = (hub.cfg.home.clone(), pro.clone());
        reach::blocking(move || write(&home, &q, |all| all["against"] = version)).await?;
        answered(hub, &pro).await;
        return Ok(json!({}))
    }
    let (of, name) = named(Of::Nets).or_else(|| named(Of::Parts)).or_else(|| named(Of::Cases)).ok_or("net, ref or case is missing")?;
    if crate::copy::on() { return Err(COPY.into()) }
    if method == "mgmt.power.show" {
        let names = if of == Of::Nets { "nets" } else { "references" };
        let mut what = json!([name]);
        if of == Of::Cases { // the parts at fault
            let (home, q) = (hub.cfg.home.clone(), pro.clone());
            let all = tokio::task::spawn_blocking(move || load(&home, &q, of)).await.map_err(|e| e.to_string())?;
            what = all.into_iter().find(|c| c["case"] == name.as_str()).map(|c| c["fault"].clone()).unwrap_or_default();
            if what.as_array().is_none_or(|w| w.is_empty()) { return Ok(json!({})) }
        }
        return xprobe::select(hub, &json!({"project": pro, names: what, "zoom": of != Of::Cases, "quick": true})).await
    }
    let (home, q) = (hub.cfg.home.clone(), pro.clone());
    tokio::task::spawn_blocking(move || change(&home, &q, of, |mut asks| { asks.retain(|a| a[of.name()] != name.as_str()); asks })).await.map_err(|e| e.to_string())??;
    answered(hub, &pro).await;
    Ok(json!({}))
}
pub struct PowerRpc;
impl RpcHandler for PowerRpc {
    fn methods(&self) -> &'static [&'static str] { &["mgmt.power.show", "mgmt.power.map", "mgmt.power.film", "mgmt.power.run", "mgmt.power.live", "mgmt.power.forget", "mgmt.power.compare"] }
    fn call<'a>(&'a self, hub: &'a Arc<Hub>, _who: &'a Caller, id: &'a Value, method: &'a str, p: &'a Value) -> Fut<'a, Vec<Value>> {
        Box::pin(async move {
            vec![match request(hub, method, p).await {
                Ok(v) => json!({"t":"reply","id":id,"ok":true,"result":v}),
                Err(e) => json!({"t":"reply","id":id,"ok":false,"error":e}),
            }]
        })
    }
}

#[cfg(test)]
#[path = "powerpanel_tests.rs"]
mod tests;
