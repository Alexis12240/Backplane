//! The Power management panel (docs/MANAGEMENT.md, "Power"): for each net asked about with `kicad_copper` (kicad/copper.rs), the volts lost
//! in its copper, the watts, and its most loaded track or via. The hub keeps the last question of each net, per project
//! (`<home>/mgmt/power/<digest>.json`: the source pad and the loads, never an answer), and works them all out again when the board is saved.
//! Published as info `mgmt.power.<digest>`: {badge, board, ask, more, rows, versions, against}. RPCs: `mgmt.power.show {project, net}` selects
//! the net in the open KiCad and lights it in the viewers; `mgmt.power.forget {project, net}` drops a row; `mgmt.power.compare {project, rev}`
//! asks the same questions of the board as that commit has it, and each row then says what changed. Pure rules first (`keep`, `row`,
//! `beside`, `data`), tested.
use super::{copper, embed, formal::extract, kserve as ks, mgmt, xprobe};
use crate::{api::{Caller, Fut, RpcHandler}, files::{git, reach}, hub::Hub};
use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, time::Duration};

/// The nets a project keeps, the loads and warnings a row lists (it counts the other loads), and the published size (the info's own bound is 64 KiB).
const MAX_NETS: usize = 40;
const MAX_LOADS: usize = 8;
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
/// What is kept of a project: its questions, and the version compared with ({rev, label, at}, Null for none).
#[derive(Default)]
struct Kept { asks: Vec<Value>, against: Value }
fn load(home: &Path, pro: &str) -> Kept {
    let v = std::fs::read(file(home, pro)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or_default();
    Kept { asks: v["asks"].as_array().cloned().unwrap_or_default(), against: v["against"].clone() }
}
/// Changes what is kept of a project, one writer at a time.
fn change(home: &Path, pro: &str, f: impl FnOnce(&mut Kept)) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (path, e) = (file(home, pro), |e: std::io::Error| format!("the Power panel's nets could not be kept: {e}"));
    let mut k = load(home, pro); f(&mut k);
    let text = json!({"project": pro, "asks": k.asks, "against": k.against}).to_string();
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
/// The panel's value: what needs the person first (errors, then the most loaded nets), what was not worked out last. Past MAX_BYTES the
/// rows lose their warnings and all but the worst load, then the last rows go (`more` counts them).
fn data(board: &str, mut rows: Vec<Value>, versions: &[Value], against: &Value) -> Value {
    for r in &mut rows { trim(r, MAX_LOADS) }
    let rank = |r: &Value| match r["status"].as_str() { Some("error") => 0, Some("computed") => 1, _ => 2 };
    rows.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b["load"].as_f64().unwrap_or(0.0).total_cmp(&a["load"].as_f64().unwrap_or(0.0))).then_with(|| a["net"].as_str().cmp(&b["net"].as_str())));
    let bad = rows.iter().any(|r| r["tone"] == "bad");
    let n = rows.iter().filter(|r| r["tone"] == "bad" || r["tone"] == "warn").count();
    let all = rows.len();
    let make = |rows: &[Value]| json!({"badge": {"n": n, "tone": if bad { "bad" } else if n > 0 { "warn" } else { "" }}, "board": board, "ask": ASK, "more": all - rows.len(), "rows": rows, "versions": versions, "against": against});
    let mut v = make(&rows);
    if v.to_string().len() > MAX_BYTES {
        for r in &mut rows { r["warnings"] = json!([]); trim(r, 1) }
        v = make(&rows);
        while v.to_string().len() > MAX_BYTES && rows.pop().is_some() { v = make(&rows); }
    }
    v
}
/// Every question answered on one reading of a board. None: the bytes are not a finished board (the file is being saved).
fn answers(pcb: &[u8], asks: &[Value]) -> Option<Vec<Value>> {
    let b = extract::pcb(pcb)?;
    Some(asks.iter().map(|q| row(q, &copper::ask(q).and_then(|k| copper::drop(&b, &k).map(|r| copper::answer(&k, &r))))).collect())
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

// ---- publishing

#[derive(Clone, Default)]
struct Shown { at: u64, seen: String, done: String, old: (String, Option<Vec<Value>>) }
/// The projects a client shows: when, the board's stamp at the last look, the stamp and questions last published, and the version compared
/// with worked out (a commit's board never changes, so a save asks only the new one again).
static SHOWN: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
fn shown() -> &'static Mutex<HashMap<String, Shown>> { SHOWN.get_or_init(Default::default) }
fn show(pro: &str) { shown().lock().unwrap().entry(pro.to_string()).or_default().at = crate::hub::now_ms() }

/// The board of a project, and its stamp ("" when it has none).
fn board(pro: &str) -> (String, String) {
    let pcb = xprobe::files_of(pro).map(|f| f.pcb).unwrap_or_default();
    let stamp = std::fs::metadata(&pcb).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    if stamp.is_empty() { (String::new(), stamp) } else { (pcb, stamp) }
}
/// Works the panel out and publishes it, unless what is published already is of this board, these questions and these versions. One at a
/// time: a board is read whole, and a second look then finds the first one's answer.
async fn publish(hub: &Arc<Hub>, pro: &str) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let was = shown().lock().unwrap().get(pro).cloned().unwrap_or_default();
    let (home, p) = (hub.cfg.home.clone(), pro.to_string());
    let made = reach::apart(super::canonical::folder_of(pro), move || work(home, p, was)).await;
    let Ok(Some((now, old, v))) = made else { return };
    if mgmt::publish(hub, "power", pro, v).await { if let Some(s) = shown().lock().unwrap().get_mut(pro) { s.done = now; s.old = old } }
}
/// What `publish` publishes, with what it is of and the other version's answers; None when that is out already or the board is being saved.
async fn work(home: PathBuf, pro: String, was: Shown) -> Option<(String, (String, Option<Vec<Value>>), Value)> {
    let (k, (pcb, stamp)) = reach::blocking(move || (load(&home, &pro), board(&pro))).await;
    let list = if pcb.is_empty() { vec![] } else { versions(&pcb).await };
    let now = format!("{stamp}|{}", json!([k.asks, k.against, list]));
    if now == was.done { return None }
    if pcb.is_empty() { return Some((now, was.old, data("", vec![], &[], &Value::Null))) }
    let rev = k.against["rev"].as_str().unwrap_or("");
    let key = json!([rev, k.asks]).to_string();
    let before = if rev.is_empty() || was.old.0 == key { None } else { board_at(&pcb, rev).await };
    reach::blocking(move || {
        let old = if k.against.is_null() { Default::default() } else if was.old.0 == key { was.old } else { (key, before.and_then(|b| answers(&b, &k.asks))) };
        let mut rows = if k.asks.is_empty() { vec![] } else { answers(&std::fs::read(&pcb).ok()?, &k.asks)? };
        if let Some(o) = &old.1 { rows = rows.into_iter().zip(o).map(|(r, o)| beside(r, o)).collect() }
        let v = data(&pcb, rows.clone(), &list, &against(&k.against, &rows, old.1.is_some()));
        Some((now, if old.1.is_some() { old } else { Default::default() }, v)) // a version that could not be read is tried again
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
/// The MCP tool `kicad_copper`: its answer, and the question kept for the panel unless `keep` is false or it had no answer.
pub async fn tool(hub: &Arc<Hub>, a: &Value) -> (bool, Value) {
    let (ok, mut v) = copper::tool(a).await;
    if !ok || a["keep"] == false || crate::copy::on() { return (ok, v) }
    let (Ok(q), Some(pro)) = (copper::ask(a), project_of(hub, a["path"].as_str().unwrap_or("")).await) else { return (ok, v) };
    let (home, p) = (hub.cfg.home.clone(), pro.clone());
    match tokio::task::spawn_blocking(move || change(&home, &p, |k| k.asks = keep(std::mem::take(&mut k.asks), &kept(&q)))).await {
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
    if crate::copy::on() { return Err("a hub on a copied log (BACKPLANE_COPY=1) does not control GUI KiCad or change the panel".into()) }
    let (home, q) = (hub.cfg.home.clone(), pro.clone());
    if method == "mgmt.power.compare" {
        let rev = p["rev"].as_str().ok_or("rev is missing (\"\" to stop comparing)")?.to_string();
        let version = if rev.is_empty() { Value::Null } else {
            let list = reach::apart(super::canonical::folder_of(&pro), move || async move { let pcb = reach::blocking(move || board(&q).0).await; versions(&pcb).await }).await.map_err(|_| "the project's folder does not answer")?;
            list.into_iter().find(|v| v["rev"] == rev.as_str()).ok_or("not one of the board's versions")?
        };
        let q = pro.clone();
        reach::blocking(move || change(&home, &q, |k| k.against = version)).await?;
        publish(hub, &pro).await;
        return Ok(json!({}))
    }
    let net = p["net"].as_str().filter(|n| !n.is_empty()).ok_or("net is missing")?.to_string();
    if method == "mgmt.power.show" { return xprobe::select(hub, &json!({"project": pro, "nets": [net], "zoom": true, "quick": true})).await }
    reach::blocking(move || change(&home, &q, |k| k.asks.retain(|a| a["net"] != net.as_str()))).await?;
    publish(hub, &pro).await;
    Ok(json!({}))
}
pub struct PowerRpc;
impl RpcHandler for PowerRpc {
    fn methods(&self) -> &'static [&'static str] { &["mgmt.power.show", "mgmt.power.forget", "mgmt.power.compare"] }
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
