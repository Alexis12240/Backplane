//! The Power management panel (docs/MANAGEMENT.md, "Power"): for each net asked about with `kicad_copper` (kicad/copper.rs), the volts lost
//! in its copper, the watts, and its most loaded track or via. The hub keeps the last question of each net, per project
//! (`<home>/mgmt/power/<digest>.json`: the source pad and the loads, never an answer), and works them all out again when the board is saved.
//! Published as info `mgmt.power.<digest>`: {badge, board, ask, more, rows}. RPCs: `mgmt.power.show {project, net}` selects the net in the
//! open KiCad and lights it in the viewers; `mgmt.power.map {project, net, kind}` is the net's copper coloured by volts or current, drawn over
//! the board (kicad/copper_map.rs); `mgmt.power.forget {project, net}` drops a row. Pure rules first (`keep`, `row`, `data`), tested.
use super::{copper::{self, map::{self, Kind}}, embed, formal::extract, kserve as ks, mgmt, xprobe};
use crate::{api::{Caller, Fut, RpcHandler}, files::reach, hub::Hub};
use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, time::Duration};

/// The nets a project keeps, the loads and warnings a row lists (it counts the other loads), and the published size (the info's own bound is 64 KiB).
const MAX_NETS: usize = 40;
const MAX_LOADS: usize = 8;
const MAX_WARNINGS: usize = 4;
const MAX_BYTES: usize = 60 * 1024;
/// How long after a client last showed a project its board is still looked at, and how often.
const WATCH_MS: u64 = 30 * 60_000;
const LOOK: Duration = Duration::from_secs(2);

/// What the panel's button sends the agent as the person's message.
const ASK: &str = "Fill in this board's Power panel: for each supply net, find the pad its current comes from and the pads that draw it, take each load's amps from the datasheets or the schematic, and ask kicad_copper about that net. Do the ground return too. Say where each current comes from, and ask me about any you cannot find instead of guessing.";

// ---- the questions kept

/// `asks` with this question in place of the net's last one, newest last, the oldest dropped past MAX_NETS.
fn keep(mut asks: Vec<Value>, q: &Value) -> Vec<Value> {
    asks.retain(|a| a["net"] != q["net"]);
    asks.push(q.clone());
    let over = asks.len().saturating_sub(MAX_NETS);
    asks.drain(..over); asks
}
/// A question as it is kept: `kicad_copper`'s own arguments without the path.
fn kept(q: &copper::Ask) -> Value {
    json!({"net": q.net, "source": q.source, "loads": q.loads.iter().map(|(p, a)| json!({"pad": p, "amps": a})).collect::<Vec<_>>(), "copper_c": q.copper_c, "plating_um": q.plating_um})
}
fn file(home: &Path, pro: &str) -> PathBuf { home.join("mgmt").join("power").join(format!("{}.json", ks::digest(pro))) }
fn load(home: &Path, pro: &str) -> Vec<Value> {
    std::fs::read(file(home, pro)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["asks"].as_array().cloned()).unwrap_or_default()
}
/// Changes a project's kept questions, one writer at a time.
fn change(home: &Path, pro: &str, f: impl FnOnce(Vec<Value>) -> Vec<Value>) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (path, e) = (file(home, pro), |e: std::io::Error| format!("the Power panel's nets could not be kept: {e}"));
    let text = json!({"project": pro, "asks": f(load(home, pro))}).to_string();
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
/// The panel's value: what needs the person first (errors, then the most loaded nets), what was not worked out last. Past MAX_BYTES the
/// rows lose their warnings and all but the worst load, then the last rows go (`more` counts them).
fn data(board: &str, mut rows: Vec<Value>) -> Value {
    let rank = |r: &Value| match r["status"].as_str() { Some("error") => 0, Some("computed") => 1, _ => 2 };
    rows.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b["load"].as_f64().unwrap_or(0.0).total_cmp(&a["load"].as_f64().unwrap_or(0.0))).then_with(|| a["net"].as_str().cmp(&b["net"].as_str())));
    let bad = rows.iter().any(|r| r["tone"] == "bad");
    let n = rows.iter().filter(|r| r["tone"] == "bad" || r["tone"] == "warn").count();
    let all = rows.len();
    let make = |rows: &[Value]| json!({"badge": {"n": n, "tone": if bad { "bad" } else if n > 0 { "warn" } else { "" }}, "board": board, "ask": ASK, "more": all - rows.len(), "rows": rows});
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
struct Answered { net: String, row: Value, maps: Option<Arc<[String; 2]>> }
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
        let (b, mut maps) = (b.as_ref()?, None);
        let row = row(q, &copper::ask(q).and_then(|k| copper::mapped(b, &k).map(|(r, field)| {
            maps = field.map(|f| Arc::new(Kind::ALL.map(|kind| map::draw(&f, kind).to_string())));
            copper::answer(&k, &r)
        })));
        made.insert(key, Answered { net: q["net"].as_str().unwrap_or("").into(), row, maps });
    }
    Some(made)
}

// ---- publishing

#[derive(Clone)]
struct Shown { at: u64, seen: String, done: String }
/// The projects a client shows: when, the board's stamp at the last look, and the stamp and questions last published.
static SHOWN: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
fn shown() -> &'static Mutex<HashMap<String, Shown>> { SHOWN.get_or_init(Default::default) }
/// Each project's questions as last worked out, and the stamp of the board they are of: the maps are made with the rows, so a press draws one at once.
fn worked() -> &'static Mutex<HashMap<String, (String, Made)>> { static MADE: OnceLock<Mutex<HashMap<String, (String, Made)>>> = OnceLock::new(); MADE.get_or_init(Default::default) }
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
            let asks = load(&home, &p);
            let (pcb, stamp) = board(&p);
            let now = format!("{stamp}|{}", json!(asks));
            if now == was { return None }
            let had = worked().lock().unwrap().get(&p).filter(|w| w.0 == stamp).map(|w| w.1.clone()).unwrap_or_default();
            let made = if asks.is_empty() || pcb.is_empty() { Made::new() } else { answers(&pcb, &asks, &had)? };
            let v = data(&pcb, made.values().map(|a| a.row.clone()).collect());
            worked().lock().unwrap().insert(p, (stamp, made));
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
/// The MCP tool `kicad_copper`: its answer, and the question kept for the panel unless `keep` is false or it had no answer.
pub async fn tool(hub: &Arc<Hub>, a: &Value) -> (bool, Value) {
    let (ok, mut v) = copper::tool(a).await;
    if !ok || a["keep"] == false || crate::copy::on() { return (ok, v) }
    let (Ok(q), Some(pro)) = (copper::ask(a), project_of(hub, a["path"].as_str().unwrap_or("")).await) else { return (ok, v) };
    let (home, p) = (hub.cfg.home.clone(), pro.clone());
    match tokio::task::spawn_blocking(move || change(&home, &p, |asks| keep(asks, &kept(&q)))).await {
        Ok(Ok(())) => { v["panel"] = json!("kept in the Power panel"); let h = hub.clone(); tokio::spawn(async move { publish(&h, &pro).await }); }
        Ok(Err(e)) => v["panel"] = json!(e),
        Err(_) => {}
    }
    (ok, v)
}

async fn request(hub: &Arc<Hub>, method: &str, p: &Value) -> Result<Value, String> {
    let pro = embed::resolve_pro_apart(p["project"].as_str().unwrap_or("")).await?;
    let dir = Path::new(&pro).parent().and_then(|p| p.to_str()).unwrap_or("").to_string();
    if !super::known_root(hub, &dir, "").await { return Err("not in a project this hub knows".into()) }
    let net = p["net"].as_str().filter(|n| !n.is_empty()).ok_or("net is missing")?.to_string();
    if method == "mgmt.power.map" {
        let kind = p["kind"].as_str().and_then(Kind::of).ok_or("kind is voltage or current")?;
        show(&pro); publish(hub, &pro).await; // nothing to do when the board and the questions are those published
        let text = worked().lock().unwrap().get(&pro).and_then(|w| w.1.values().find(|a| a.net == net)).and_then(|a| a.maps.as_ref()).map(|m| m[kind as usize].clone()).ok_or_else(|| format!("{net} has no map: its copper is not worked out"))?;
        let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        v["project"] = p["project"].clone(); v["net"] = json!(net);
        return Ok(v)
    }
    if crate::copy::on() { return Err("a hub on a copied log (BACKPLANE_COPY=1) does not control GUI KiCad or change the panel".into()) }
    if method == "mgmt.power.show" { return xprobe::select(hub, &json!({"project": pro, "nets": [net], "zoom": true, "quick": true})).await }
    let (home, q) = (hub.cfg.home.clone(), pro.clone());
    tokio::task::spawn_blocking(move || change(&home, &q, |mut asks| { asks.retain(|a| a["net"] != net.as_str()); asks })).await.map_err(|e| e.to_string())??;
    publish(hub, &pro).await;
    Ok(json!({}))
}
pub struct PowerRpc;
impl RpcHandler for PowerRpc {
    fn methods(&self) -> &'static [&'static str] { &["mgmt.power.show", "mgmt.power.map", "mgmt.power.forget"] }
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
