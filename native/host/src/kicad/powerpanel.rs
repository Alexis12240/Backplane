//! The Power management panel (docs/MANAGEMENT.md, "Power"): for each net asked about with `kicad_copper` (kicad/copper.rs), the volts lost
//! in its copper, the watts, and its most loaded track or via. The hub keeps the last question of each net, per project
//! (`<home>/mgmt/power/<digest>.json`: the source pad and the loads, never an answer), and works them all out again when the board is saved.
//! Published as info `mgmt.power.<digest>`: {badge, board, ask, more, rows, heat}. `heat` is the parts asked about with `kicad_heat`
//! (kicad/heat.rs), kept and worked out the same way: {ask, more, rows}. RPCs: `mgmt.power.show {project, net | ref}` selects the net or part in
//! the open KiCad and lights it in the viewers; `mgmt.power.forget {project, net | ref}` drops a row. Pure rules first (`keep`, `row`, `data`), tested.
use super::{copper, embed, heat, formal::extract, kserve as ks, mgmt, xprobe};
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
    if !v["hot"].is_null() { o["hot"] = v["hot"].clone() }
    o["most_loaded"] = v["most_loaded"].clone();
    let m = &v["most_loaded"];
    let load = match (m["amps"].as_f64(), m["limit_amps"].as_f64()) { (Some(a), Some(l)) if l > 0.0 => a / l, _ => 0.0 };
    o["load"] = json!((load * 1000.0).round() / 1000.0);
    o["over"] = v["over_limit"].clone();
    o["tone"] = json!(if v["over_limit"].as_u64().unwrap_or(0) > 0 { "warn" } else { "" });
    o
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
/// Every question answered on one reading of the board. None: the file is not a finished board (it is being saved).
fn answers(pcb: &str, asks: &[Value], parts: &[Value]) -> Option<(Vec<Value>, Vec<Value>)> {
    let b = extract::pcb(&std::fs::read(pcb).ok()?)?;
    Some((asks.iter().map(|q| row(q, &copper::ask(q).and_then(|k| copper::drop(&b, &k).map(|r| copper::answer(&k, &r))))).collect(),
        parts.iter().map(|q| heat_row(q, &heat::ask(q).and_then(|k| heat::answer(&b, &k)))).collect()))
}

// ---- publishing

#[derive(Clone)]
struct Shown { at: u64, seen: String, done: String }
/// The projects a client shows: when, the board's stamp at the last look, and the stamp and questions last published.
static SHOWN: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
fn shown() -> &'static Mutex<HashMap<String, Shown>> { SHOWN.get_or_init(Default::default) }
fn show(pro: &str) { shown().lock().unwrap().entry(pro.to_string()).or_insert(Shown { at: 0, seen: String::new(), done: String::new() }).at = crate::hub::now_ms() }

/// The board of a project, and its stamp ("" when it has none).
fn board(pro: &str) -> (String, String) {
    let pcb = xprobe::files_of(pro).map(|f| f.pcb).unwrap_or_default();
    let stamp = std::fs::metadata(&pcb).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    if stamp.is_empty() { (String::new(), stamp) } else { (pcb, stamp) }
}
/// Works the panel out and publishes it, unless what is published already is of this board and these questions. One at a time: a board is
/// read whole, and a second look then finds the first one's answer.
async fn publish(hub: &Arc<Hub>, pro: &str) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let was = shown().lock().unwrap().get(pro).map(|s| s.done.clone()).unwrap_or_default();
    let (home, p) = (hub.cfg.home.clone(), pro.to_string());
    let made = reach::apart(super::canonical::folder_of(pro), move || async move {
        tokio::task::spawn_blocking(move || {
            let (asks, parts) = (load(&home, &p, Of::Nets), load(&home, &p, Of::Parts));
            let (pcb, stamp) = board(&p);
            let now = format!("{stamp}|{}", json!([asks, parts]));
            if now == was { return None }
            let (rows, hot) = if (asks.is_empty() && parts.is_empty()) || pcb.is_empty() { Default::default() } else { answers(&pcb, &asks, &parts)? };
            Some((now, data(&pcb, rows, hot)))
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
            let pros: Vec<String> = { let mut m = shown().lock().unwrap(); m.retain(|_, s| now.saturating_sub(s.at) < WATCH_MS); m.keys().cloned().collect() };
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
    fn methods(&self) -> &'static [&'static str] { &["mgmt.power.show", "mgmt.power.forget"] }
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
