//! The Power management panel (docs/MANAGEMENT.md, "Power"): for each net asked about with `kicad_copper` (kicad/copper.rs), the volts lost
//! in its copper, the watts, and its most loaded track or via. The hub keeps the last question of each net, per project
//! (`<home>/mgmt/power/<digest>.json`: the source pad and the loads, never an answer), and works them all out again when the board is saved.
//! Published as info `mgmt.power.<digest>`: {badge, board, ask, more, rows, heat, thermal}. `thermal` is the whole board's
//! estimated temperature (kicad/thermal.rs). `heat` is the parts asked about with `kicad_heat`
//! (kicad/heat.rs), kept and worked out the same way: {ask, more, rows}. RPCs: `mgmt.power.show {project, net | ref}` selects the net or part in
//! the open KiCad and lights it in the viewers; `mgmt.power.map {project, net, kind}` is the net's copper coloured by volts or current (kicad/copper_map.rs),
//! or without a net the board's temperature, drawn over the board; `mgmt.power.film {project}` is how it gets there over
//! time, for the 3D view; `mgmt.power.forget {project, net | ref}` drops a row. Pure rules first (`keep`, `row`, `data`), tested.
use super::{copper::{self, map::{self, Kind}}, embed, heat, thermal, formal::extract, kserve as ks, mgmt, pcb3d, xprobe};
use crate::{api::{Caller, Fut, RpcHandler}, files::reach, hub::Hub};
use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, time::Duration};

/// The nets (and the parts) a project keeps, the loads and warnings a row lists (it counts the other loads), and the published size (the info's own bound is 64 KiB).
const MAX_NETS: usize = 40;
const MAX_LOADS: usize = 8;
const MAX_WARNINGS: usize = 4;
const MAX_BYTES: usize = 60 * 1024;
/// How long after a client last showed a project its board is still looked at, and how often.
const WATCH_MS: u64 = 30 * 60_000;
const LOOK: Duration = Duration::from_secs(2);

/// What the panel's button sends the agent as the person's message.
const ASK: &str = "Fill in this board's Power panel: for each supply net, find the pad its current comes from and the pads that draw it, take each load's amps from the datasheets or the schematic, and ask kicad_copper about that net. Do the ground return too. Say where each current comes from, and ask me about any you cannot find instead of guessing.";

/// The same for the parts' temperatures.
const ASK_HEAT: &str = "Estimate the temperature of this board's parts in the Power panel: find the parts that turn the most power into heat, and for each one take the watts from its currents and voltages, the thermal resistance from junction to air and the highest junction temperature from its datasheet, and ask kicad_heat about it. Ask me how hot the air around the board gets. Say where each number comes from, and leave out any you cannot find instead of guessing.";

// ---- the questions kept

/// Which questions: the nets' (`kicad_copper`), or the parts' (`kicad_heat`). In the kept file each kind has its own list, and a question its name.
#[derive(Clone, Copy, PartialEq)]
enum Of { Nets, Parts }
impl Of {
    fn list(self) -> &'static str { match self { Of::Nets => "asks", Of::Parts => "heat" } }
    fn name(self) -> &'static str { match self { Of::Nets => "net", Of::Parts => "ref" } }
}
/// `asks` with this question in place of the last one about the same net or part, newest last, the oldest dropped past MAX_NETS.
fn keep(of: Of, mut asks: Vec<Value>, q: &Value) -> Vec<Value> {
    asks.retain(|a| a[of.name()] != q[of.name()]);
    asks.push(q.clone());
    let over = asks.len().saturating_sub(MAX_NETS);
    asks.drain(..over); asks
}
/// A question as it is kept: `kicad_copper`'s own arguments without the path.
fn kept(q: &copper::Ask) -> Value {
    json!({"net": q.net, "source": q.source, "loads": q.loads.iter().map(|(p, a)| json!({"pad": p, "amps": a})).collect::<Vec<_>>(), "copper_c": q.copper_c, "plating_um": q.plating_um})
}
fn file(home: &Path, pro: &str) -> PathBuf { home.join("mgmt").join("power").join(format!("{}.json", ks::digest(pro))) }
fn load(home: &Path, pro: &str, of: Of) -> Vec<Value> {
    std::fs::read(file(home, pro)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v[of.list()].as_array().cloned()).unwrap_or_default()
}
/// Changes a project's kept questions, one writer at a time.
fn change(home: &Path, pro: &str, of: Of, f: impl FnOnce(Vec<Value>) -> Vec<Value>) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (path, e) = (file(home, pro), |e: std::io::Error| format!("the Power panel's rows could not be kept: {e}"));
    let mut all = json!({"project": pro});
    for o in [Of::Nets, Of::Parts] { all[o.list()] = json!(load(home, pro, o)) }
    all[of.list()] = json!(f(load(home, pro, of)));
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
    o["more_loads"] = json!(loads.len().saturating_sub(MAX_LOADS));
    loads.truncate(MAX_LOADS); o["loads"] = json!(loads);
    o["loss_w"] = v["loss_w"].clone();
    o["most_loaded"] = v["most_loaded"].clone();
    let m = &v["most_loaded"];
    let load = match (m["amps"].as_f64(), m["limit_amps"].as_f64()) { (Some(a), Some(l)) if l > 0.0 => a / l, _ => 0.0 };
    o["load"] = json!((load * 1000.0).round() / 1000.0);
    o["over"] = v["over_limit"].clone();
    o["tone"] = json!(if v["over_limit"].as_u64().unwrap_or(0) > 0 { "warn" } else { "" });
    o
}
/// A part's row from `kicad_heat`'s answer to its question, or the error it gave. `tone`: `bad` when the part is gone from the board, `warn` when
/// the estimate (or the hot end of its range) is over the limit, `faint` when a number is missing: `ask` then is the request to find it.
fn heat_row(q: &Value, r: &Result<Value, String>) -> Value {
    let mut o = q.clone();
    let v = match r { Ok(v) => v, Err(e) => { o["status"] = json!("error"); o["reason"] = json!(e); o["tone"] = json!("bad"); return o } };
    for k in ["status", "junction_c", "junction_range_c", "over_limit"] { if !v[k].is_null() { o[k] = v[k].clone() } }
    let gone: Vec<&Value> = v["missing"].as_array().into_iter().flatten().collect();
    if !gone.is_empty() {
        let part = q["ref"].as_str().unwrap_or("");
        let find: Vec<String> = gone.iter().map(|m| format!("{} ({})", m["what"].as_str().unwrap_or(""), m["argument"].as_str().unwrap_or(""))).collect();
        o["missing"] = gone.iter().map(|m| m["id"].clone()).collect();
        o["ask"] = json!(format!("{part}'s temperature is not estimated yet in the Power panel. Missing: {}. Find it, or ask me instead of guessing, then ask kicad_heat about {part} again with every number: {q}.", find.join("; ")));
    }
    o["tone"] = json!(match (v["status"].as_str(), v["over_limit"].as_str()) { (Some("missing_data"), _) => "faint", (_, Some("yes" | "maybe")) => "warn", _ => "" });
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
/// The panel's value: what needs the person first (errors, then the most loaded nets), what was not worked out last. Past MAX_BYTES the
/// rows lose their warnings and all but the worst load, then the last rows go (`more` counts them).
fn data(board: &str, mut rows: Vec<Value>, parts: Vec<Value>) -> Value {
    let rank = |r: &Value| match r["status"].as_str() { Some("error") => 0, Some("computed") => 1, _ => 2 };
    rows.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b["load"].as_f64().unwrap_or(0.0).total_cmp(&a["load"].as_f64().unwrap_or(0.0))).then_with(|| a["net"].as_str().cmp(&b["net"].as_str())));
    let bad = rows.iter().chain(&parts).any(|r| r["tone"] == "bad");
    let n = rows.iter().chain(&parts).filter(|r| r["tone"] == "bad" || r["tone"] == "warn").count();
    let (all, heat) = (rows.len(), heat_data(parts));
    let make = |rows: &[Value]| json!({"heat": heat, "badge": {"n": n, "tone": if bad { "bad" } else if n > 0 { "warn" } else { "" }}, "board": board, "ask": ASK, "more": all - rows.len(), "rows": rows});
    let mut v = make(&rows);
    if v.to_string().len() > MAX_BYTES {
        for r in &mut rows {
            r["warnings"] = json!([]);
            if let Some(l) = r["loads"].as_array_mut() { let gone = l.len().saturating_sub(1); l.truncate(1); r["more_loads"] = json!(r["more_loads"].as_u64().unwrap_or(0) as usize + gone); }
        }
        v = make(&rows);
        while v.to_string().len() > MAX_BYTES && rows.pop().is_some() { v = make(&rows); }
    }
    v
}
/// A question worked out: its row, and the net's maps as JSON text in the order of `Kind::ALL` (none when it has no number).
#[derive(Clone)]
struct Answered { net: String, row: Value, maps: Option<Arc<[String; 2]>>, /** where its loss heats the board */ spots: Arc<Vec<thermal::Spot>> }
/// The questions worked out, by their own text.
type Made = HashMap<String, Answered>;
/// Every question answered on one reading of the board, but those `had` already of this same board: a net through a plane takes seconds, and
/// one question added or dropped is not a reason to work out the others. None: the file is not a finished board (it is being saved).
fn answers(pcb: &str, asks: &[Value], had: &Made) -> Option<Made> {
    let mut made = Made::new();
    let mut b = None;
    for q in asks {
        let key = q.to_string();
        if let Some(a) = had.get(&key) { made.insert(key, a.clone()); continue }
        if b.is_none() { b = Some(extract::pcb(&std::fs::read(pcb).ok()?)?) }
        let (b, mut maps, mut spots) = (b.as_ref()?, None, Arc::default());
        let row = row(q, &copper::ask(q).and_then(|k| copper::mapped(b, &k).map(|(r, field)| {
            maps = field.map(|f| { spots = Arc::new(f.spots(thermal::FINEST)); Arc::new(Kind::ALL.map(|kind| map::draw(&f, kind).to_string())) });
            copper::answer(&k, &r)
        })));
        made.insert(key, Answered { net: q["net"].as_str().unwrap_or("").into(), row, maps, spots });
    }
    Some(made)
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
    Some((rows, Warm { of, row, map: map.map(|m| Arc::new(m.to_string())), ask: Arc::new(ask), film: None }))
}

/// The sizes as text, in order: what the temperature was worked out with.
fn told(sizes: &HashMap<String, thermal::bodies::Size>) -> String { let mut v: Vec<String> = sizes.iter().map(|(r, s)| format!("{r} {:.2} {:.2} {:.2} {:.1}", s.sides.0, s.sides.1, s.high, s.volume)).collect(); v.sort(); v.join(",") }
/// How the board of the last temperature warms (thermal::film), as JSON text. A model converted since then makes `publish` work the temperature
/// out anew, and this with it.
fn film(pro: &str) -> Result<Arc<String>, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let none = "the board's temperature is not worked out";
    let w = worked().lock().unwrap().get(pro).cloned().ok_or(none)?;
    if let Some(f) = w.warm.film { return Ok(f) }
    if w.warm.map.is_none() { return Err(none.into()) }
    let (pcb, stamp) = board(pro);
    let bytes = std::fs::read(&pcb).map_err(|e| e.to_string())?;
    let b = extract::pcb(&bytes).ok_or("the board is being saved")?;
    let mut v = thermal::film(&bytes, &b, &w.warm.ask)?;
    v["of"] = w.warm.row["id"].clone();
    let text = Arc::new(v.to_string());
    if stamp == w.stamp {
        if let Some(now) = worked().lock().unwrap().get_mut(pro).filter(|n| n.stamp == w.stamp && n.warm.of == w.warm.of) { now.warm.film = Some(text.clone()) }
    }
    Ok(text)
}

// ---- publishing

#[derive(Clone)]
struct Shown { at: u64, seen: String, done: String }
/// The projects a client shows: when, the board's stamp at the last look, and the stamp and questions last published.
static SHOWN: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
fn shown() -> &'static Mutex<HashMap<String, Shown>> { SHOWN.get_or_init(Default::default) }
/// Each project's questions as last worked out, and the stamp of the board they are of: the maps are made with the rows, so a press draws one at once.
#[derive(Clone, Default)]
struct Worked { stamp: String, made: Made, warm: Warm }
/// The board's temperature as last worked out: what it was worked out from, what the panel says of it, and its map as JSON text.
#[derive(Clone, Default)]
struct Warm { of: String, row: Value, map: Option<Arc<String>>, ask: Arc<thermal::Ask>, /** how it warms, once asked for */ film: Option<Arc<String>> }
fn worked() -> &'static Mutex<HashMap<String, Worked>> { static MADE: OnceLock<Mutex<HashMap<String, Worked>>> = OnceLock::new(); MADE.get_or_init(Default::default) }
fn show(pro: &str) { shown().lock().unwrap().entry(pro.to_string()).or_insert(Shown { at: 0, seen: String::new(), done: String::new() }).at = crate::hub::now_ms() }

/// The board of a project, and its stamp ("" when it has none).
fn board(pro: &str) -> (String, String) {
    let pcb = xprobe::files_of(pro).map(|f| f.pcb).unwrap_or_default();
    let stamp = std::fs::metadata(&pcb).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    if stamp.is_empty() { (String::new(), stamp) } else { (pcb, stamp) }
}
/// Waits for the 3D view, which opens with the film, to convert the parts' models that say their sizes: until none is left, or for `STALLED`
/// looks none was done (no view is open).
async fn sized(hub: &Arc<Hub>, pro: &str) {
    const STALLED: usize = 8;
    let cli = super::ipc::runtime(hub).await.cli;
    let (mut left, mut same) = (usize::MAX, 0);
    while same < STALLED {
        let (p, c) = (pro.to_string(), cli.clone());
        let look = move || async move { tokio::task::spawn_blocking(move || { let (pcb, _) = board(&p); std::fs::read(&pcb).ok().and_then(|b| pcb3d::stream::waiting(&b, &pcb, &c, &pcb3d::models::Cache::standard()).ok()).unwrap_or(0) }).await.unwrap_or(0) };
        let now = reach::apart(super::canonical::folder_of(pro), look).await.unwrap_or(0);
        if now == 0 { return }
        (left, same) = if now < left { (now, 0) } else { (left, same + 1) };
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}
/// Works the panel out and publishes it, unless what is published already is of this board and these questions. One at a time: a board is
/// read whole, and a second look then finds the first one's answer.
async fn publish(hub: &Arc<Hub>, pro: &str) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let was = shown().lock().unwrap().get(pro).map(|s| s.done.clone()).unwrap_or_default();
    let (home, p) = (hub.cfg.home.clone(), pro.to_string());
    let cli = super::ipc::runtime(hub).await.cli;
    let made = reach::apart(super::canonical::folder_of(pro), move || async move {
        tokio::task::spawn_blocking(move || {
            let (asks, parts) = (load(&home, &p, Of::Nets), load(&home, &p, Of::Parts));
            let (pcb, stamp) = board(&p);
            // the 3D view converts the parts' models by and by: each says a part's size once it is there
            let sizes = if parts.is_empty() || pcb.is_empty() { HashMap::new() } else { std::fs::read(&pcb).ok().and_then(|b| pcb3d::stream::sizes(&b, &pcb, &cli, &pcb3d::models::Cache::standard()).ok()).unwrap_or_default() };
            let now = format!("{stamp}|{}", json!([asks, parts, told(&sizes)]));
            if now == was { return None }
            let had = worked().lock().unwrap().get(&p).filter(|w| w.stamp == stamp).cloned().unwrap_or_default();
            let made = if asks.is_empty() || pcb.is_empty() { Made::new() } else { answers(&pcb, &asks, &had.made)? };
            let (hot, warm) = if (asks.is_empty() && parts.is_empty()) || pcb.is_empty() { Default::default() } else { temperatures(&pcb, &parts, &made, sizes, had.warm)? };
            let mut v = data(&pcb, made.values().map(|a| a.row.clone()).collect(), hot);
            v["thermal"] = warm.row.clone();
            worked().lock().unwrap().insert(p, Worked { stamp, made, warm });
            Some((now, v))
        }).await.ok().flatten()
    }).await;
    let Ok(Some((now, v))) = made else { return };
    if mgmt::publish(hub, "power", pro, v).await { if let Some(s) = shown().lock().unwrap().get_mut(pro) { s.done = now } }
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
                let Ok(Ok((_, stamp))) = reach::apart(super::canonical::folder_of(&pro), move || async move { tokio::task::spawn_blocking(move || board(&p)).await }).await else { continue };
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

async fn request(hub: &Arc<Hub>, method: &str, p: &Value) -> Result<Value, String> {
    let pro = embed::resolve_pro_apart(p["project"].as_str().unwrap_or("")).await?;
    let dir = Path::new(&pro).parent().and_then(|p| p.to_str()).unwrap_or("").to_string();
    if !super::known_root(hub, &dir, "").await { return Err("not in a project this hub knows".into()) }
    let named = |of: Of| p[of.name()].as_str().filter(|n| !n.is_empty()).map(|n| (of, n.to_string()));
    if method == "mgmt.power.map" {
        // `net` is left out for the temperature, which is the whole board's
        let (net, kind) = (p["net"].as_str().unwrap_or(""), p["kind"].as_str().unwrap_or(""));
        show(&pro); publish(hub, &pro).await; // nothing to do when the board and the questions are those published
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
    if method == "mgmt.power.film" {
        show(&pro); sized(hub, &pro).await; publish(hub, &pro).await;
        let q = pro.clone();
        let text = reach::apart(super::canonical::folder_of(&pro), move || async move { tokio::task::spawn_blocking(move || film(&q)).await.map_err(|e| e.to_string())? }).await.map_err(|_| "the board's folder does not answer")??;
        let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        v["project"] = p["project"].clone();
        return Ok(v)
    }
    let (of, name) = named(Of::Nets).or_else(|| named(Of::Parts)).ok_or("net or ref is missing")?;
    if crate::copy::on() { return Err("a hub on a copied log (BACKPLANE_COPY=1) does not control GUI KiCad or change the panel".into()) }
    if method == "mgmt.power.show" {
        let names = match of { Of::Nets => "nets", Of::Parts => "references" };
        return xprobe::select(hub, &json!({"project": pro, names: [name], "zoom": true, "quick": true})).await
    }
    let (home, q) = (hub.cfg.home.clone(), pro.clone());
    tokio::task::spawn_blocking(move || change(&home, &q, of, |mut asks| { asks.retain(|a| a[of.name()] != name.as_str()); asks })).await.map_err(|e| e.to_string())??;
    publish(hub, &pro).await;
    Ok(json!({}))
}
pub struct PowerRpc;
impl RpcHandler for PowerRpc {
    fn methods(&self) -> &'static [&'static str] { &["mgmt.power.show", "mgmt.power.map", "mgmt.power.film", "mgmt.power.forget"] }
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
