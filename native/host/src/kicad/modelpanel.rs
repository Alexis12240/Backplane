//! The 3D models management panel (docs/kicad-models.md): the parts of the board that the 3D view draws as a box or nearly one, what could take
//! their models' place, and the change itself. `partmodels.rs` has the rules.
//! Published as info `mgmt.models.<digest>`: {badge, board, folder, counts: {none, missing, simple, generic, own}, fills, more, rows: [{id, refs, footprint,
//! values, mpn, mfr, grade, faces, model, offer?: {path, from, faces}, back, fit?, ask}]}. A row is the parts of one footprint and part number
//! that have the same model, the worst grade first.
//! RPCs, `refs` naming a row's parts: `mgmt.models.show {project, refs}` lights them, and says where the first is
//! (`look: {at: [x, y], half, back}`, mm, y up) for the 3D view's camera; `mgmt.models.set {project, refs, path?, thread?}` puts a
//! model on them (the row's offer without `path`, else a STEP or VRML file on this machine, copied into the project's `3dmodels` folder);
//! `mgmt.models.fill {project}` puts KiCad's own on every part whose footprint or missing file has its name, as one change;
//! `mgmt.models.turn` turns it a quarter; `mgmt.models.back` puts back what they had. The board is written by KiCad (`kicad_edit`), as the
//! thread's change, and the answer says what the saved file shows.
use super::{bomedit, bompanel, embed, ipc, kserve as ks, mgmt, partmodels::{self as pm, Grade, Look}, pcb3d::{self, models::{self, Cache, Env}, Board, Footprint, ModelRef}, stepglb, xprobe};
use crate::{api::{Caller, Fut, RpcHandler}, files::reach, hub::Hub};
use serde_json::{json, Map, Value};
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}, time::Duration};

const MAX_ROWS: usize = 200;
const MAX_BYTES: usize = 60 * 1024;
const WATCH_MS: u64 = 30 * 60_000;
const LOOK: Duration = Duration::from_secs(3);
/// The largest model file taken.
const MAX_FILE: u64 = 100 << 20;
/// The project's folder for the models put on from here.
const FOLDER: &str = "3dmodels";

/// What "Ask the agent" sends as the person's message, for one row. None without a part number: there is no telling whose model to look for.
fn ask(refs: &[String], mpn: &str, mfr: &str, footprint: &str, dir: &Path) -> Option<String> {
    if mpn.is_empty() { return None }
    let file = dir.join(FOLDER).join(format!("{}.step", safe(mpn)));
    Some(format!("Find the manufacturer's 3D model (STEP) of {}{}{mpn}, for {} (footprint {footprint}). Take it from the manufacturer's own site, or from a library the manufacturer's page for the part links to, and check that it is this exact part number and package. Save the file unchanged as {} and tell me the page it came from and its terms of use. Do not change the board: the 3D models panel offers the file once it is there. If there is no such model, or it needs an account, say so and give me the link instead of using a similar one.",
        mfr, if mfr.is_empty() { "" } else { " " }, refs.iter().take(12).cloned().collect::<Vec<_>>().join(", "), file.display()))
}
/// A name for a file: letters, digits, `.`, `-`, `_`.
fn safe(s: &str) -> String {
    let t: String = s.trim().chars().take(80).map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
    if t.trim_matches(['.', '_']).is_empty() { "model".into() } else { t.trim_start_matches('.').into() }
}

// ---- the board and what it names

struct Seen { pcb: String, dir: PathBuf, board: Board, env: Env, embedded: HashMap<String, PathBuf> }
impl Seen {
    fn look(&self) -> Look<'_> { Look { dir: &self.dir, env: &self.env, embedded: &self.embedded } }
    fn part(&self, r: &str) -> Option<&Footprint> { self.board.footprints.iter().find(|f| f.reference == r) }
}
fn read(pro: &str, cli: &str) -> Result<Seen, String> {
    let pcb = xprobe::files_of(pro).map(|f| f.pcb).filter(|p| !p.is_empty()).ok_or("this project has no board")?;
    let bytes = std::fs::read(&pcb).map_err(|e| e.to_string())?;
    let embedded = models::embedded(&bytes, &Cache::standard().embedded_dir());
    Ok(Seen { dir: pcb3d::stream::board_dir(&pcb), board: pcb3d::parse::board(&bytes)?, env: Env::system((!cli.is_empty()).then(|| Path::new(cli))), embedded, pcb })
}
/// What a look at the project compares: its board's stamp and the model files in its folder.
fn stamp(pro: &str) -> String {
    let of = |p: &Path| std::fs::metadata(p).map(|m| format!("{}:{:?}", m.len(), m.modified().ok())).unwrap_or_default();
    let Some(pcb) = xprobe::files_of(pro).map(|f| f.pcb).filter(|p| !p.is_empty()) else { return "none".into() };
    let files: String = pm::project_files(&pcb3d::stream::board_dir(&pcb)).iter().map(|p| format!("{}={};", p.display(), of(p))).collect();
    format!("{}|{}", of(Path::new(&pcb)), ks::digest(&files))
}

/// The models a part had before this panel changed them, and how the last one was seated: `<home>/mgmt/models/<digest>.json`.
fn kept_file(home: &Path, pro: &str) -> PathBuf { home.join("mgmt").join("models").join(format!("{}.json", ks::digest(pro))) }
fn kept(home: &Path, pro: &str) -> Map<String, Value> {
    std::fs::read(kept_file(home, pro)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["parts"].as_object().cloned()).unwrap_or_default()
}
fn keep(home: &Path, pro: &str, f: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (path, mut m) = (kept_file(home, pro), kept(home, pro));
    f(&mut m);
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(home));
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json!({"project": pro, "parts": m}).to_string()).and_then(|_| crate::plat::fs::rename(&tmp, &path)).map_err(|e| format!("the earlier model could not be kept: {e}"))
}
fn ref_json(m: &ModelRef) -> Value { json!({"path": m.path, "offset": m.offset, "scale": m.scale, "rotate": m.rotate, "hide": m.hide, "opacity": m.opacity}) }
fn ref_of(v: &Value) -> Option<ModelRef> {
    let three = |k: &str| Some([v[k][0].as_f64()?, v[k][1].as_f64()?, v[k][2].as_f64()?]);
    Some(ModelRef { path: v["path"].as_str()?.into(), offset: three("offset")?, scale: three("scale")?, rotate: three("rotate")?, hide: v["hide"] == true, opacity: v["opacity"].as_f64().unwrap_or(1.0) })
}
fn same(a: &[ModelRef], b: &[ModelRef]) -> bool {
    let near = |x: &[f64; 3], y: &[f64; 3]| x.iter().zip(y).all(|(p, q)| (p - q).abs() < 2e-3);
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.path == y.path && near(&x.offset, &y.offset) && near(&x.scale, &y.scale) && near(&x.rotate, &y.rotate))
}

/// The panel's data. `parts`: the part number and maker of each reference, from the schematic.
fn data(s: &Seen, parts: &HashMap<String, (String, String)>, had: &Map<String, Value>) -> Value {
    let look = s.look();
    let (pads, _) = pm::pads(&s.board);
    let files = pm::project_files(&s.dir);
    let var = pm::library_var(&s.board);
    let mut counts: BTreeMap<&str, usize> = [Grade::None, Grade::Missing, Grade::Simple, Grade::Generic, Grade::Own].iter().map(|g| (g.id(), 0)).collect();
    // one row a kind of part: what is read of a model is read once
    let mut rows: BTreeMap<(Grade, String), (Vec<String>, Value)> = Default::default();
    let mut fps: Vec<&Footprint> = s.board.footprints.iter().filter(|f| pm::real(f)).collect();
    fps.sort_by_key(|f| natural(&f.reference));
    for f in fps {
        let n = pads.get(&f.reference).map_or(0, Vec::len);
        let (g, faces) = pm::grade(f, n, &look);
        *counts.entry(g.id()).or_default() += 1;
        let none = (String::new(), String::new());
        let (mpn, mfr) = parts.get(&f.reference).unwrap_or(&none);
        let mpn = &name_of(mpn, &f.value);
        let model = pm::shown(f).first().map(|m| m.path.trim().to_string()).unwrap_or_default();
        let was = had.get(&f.reference);
        let key = format!("{}\n{mpn}\n{model}\n{}", f.name, was.is_some());
        let row = rows.entry((g, key)).or_insert_with(|| {
            let offer = pm::offer(f, mpn, g, faces, n, &look, &files, &var).map(|o| json!({"path": o.path, "from": o.from, "faces": o.faces, "seated": o.seated}));
            (vec![], json!({"footprint": f.name, "values": [], "mpn": mpn, "mfr": mfr, "grade": g.id(), "faces": faces, "model": model, "offer": offer,
                "back": was.is_some(), "fit": was.map_or(Value::Null, |w| w["fit"].clone())}))
        });
        row.0.push(f.reference.clone());
        if let Some(v) = row.1["values"].as_array_mut().filter(|v| v.len() < 6 && !f.value.is_empty() && !v.iter().any(|x| *x == f.value.as_str())) { v.push(json!(f.value)) }
    }
    let fills = rows.values().filter(|r| r.1["offer"]["seated"] == true).map(|r| r.0.len()).sum::<usize>();
    let poor: usize = [Grade::None, Grade::Missing, Grade::Simple].iter().map(|g| counts[g.id()]).sum();
    let all = rows.len();
    let mut out = vec![];
    // in the grades' order, and in each the parts' own
    let mut rows: Vec<((Grade, String), (Vec<String>, Value))> = rows.into_iter().collect();
    rows.sort_by_key(|((g, _), (refs, _))| (*g, natural(&refs[0])));
    let mut size = 0;
    for (_, (refs, mut v)) in rows.into_iter().take(MAX_ROWS) {
        v["id"] = json!(refs[0]);
        if let Some(t) = ask(&refs, v["mpn"].as_str().unwrap_or(""), v["mfr"].as_str().unwrap_or(""), v["footprint"].as_str().unwrap_or(""), &s.dir) { v["ask"] = json!(t) }
        v["refs"] = json!(refs);
        size += v.to_string().len();
        if size > MAX_BYTES { break }
        out.push(v);
    }
    json!({"badge": {"n": poor, "tone": "warn"}, "board": Path::new(&s.pcb).file_name().unwrap_or_default().to_string_lossy(), "folder": s.dir.join(FOLDER).to_string_lossy(),
        "counts": counts, "fills": fills, "more": all - out.len(), "rows": out})
}
/// What to look a part up by: its part number, else its value when that is written like one ("TYPEC-305-ACP16H458", not "100nF" or "Conn_01x04").
fn name_of(mpn: &str, value: &str) -> String {
    if !mpn.is_empty() { return mpn.into() }
    let like = value.len() >= 6 && !value.contains('_') && value.bytes().any(|b| b.is_ascii_uppercase()) && value.bytes().filter(u8::is_ascii_digit).count() >= 2;
    if like { value.trim().into() } else { String::new() }
}
/// "R2" before "R10".
fn natural(r: &str) -> (String, u64, String) {
    let l = r.trim_end_matches(|c: char| !c.is_ascii_alphabetic()).to_string();
    (l.clone(), r[l.len()..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0), r.to_string())
}

// ---- publishing

struct Shown { at: u64, seen: String, done: String }
static SHOWN: OnceLock<Mutex<HashMap<String, Shown>>> = OnceLock::new();
fn shown() -> &'static Mutex<HashMap<String, Shown>> { SHOWN.get_or_init(Default::default) }
fn show(pro: &str) { shown().lock().unwrap().entry(pro.to_string()).or_insert(Shown { at: 0, seen: String::new(), done: String::new() }).at = crate::hub::now_ms() }

async fn publish(hub: &Arc<Hub>, pro: &str) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let (home, p, cli) = (hub.cfg.home.clone(), pro.to_string(), ipc::runtime(hub).await.cli);
    let was = shown().lock().unwrap().get(pro).map(|s| s.done.clone()).unwrap_or_default();
    let made = reach::apart(super::canonical::folder_of(pro), move || async move { tokio::task::spawn_blocking(move || {
        let had = kept(&home, &p);
        let sch = bompanel::sch_of(&p);
        let now = format!("{}|{}|{:?}", stamp(&p), ks::digest(&json!(had).to_string()), std::fs::metadata(&sch).ok().and_then(|m| m.modified().ok()));
        if now == was { return None }
        let v = match read(&p, &cli) {
            Ok(s) => { let parts = bompanel::parts_now(&p, &sch).0.into_iter().map(|x| (x.reference, (x.mpn, x.mfr))).collect(); data(&s, &parts, &had) }
            // a board half saved is looked at again
            Err(_) if stamp(&p) != "none" => return None,
            Err(_) => json!({"board": "", "rows": []}),
        };
        Some((now, v))
    }).await.ok().flatten() }).await;
    let Ok(Some((now, v))) = made else { return };
    if mgmt::publish(hub, "models", pro, v).await { if let Some(s) = shown().lock().unwrap().get_mut(pro) { s.done = now } }
}

pub struct ModelPanel;
impl mgmt::Panel for ModelPanel {
    fn id(&self) -> &'static str { "models" }
    fn label(&self) -> &'static str { "3D models" }
    fn watch(&self, hub: &Arc<Hub>, project: &str) {
        show(project);
        let (h, p) = (hub.clone(), project.to_string());
        tokio::spawn(async move { publish(&h, &p).await });
    }
}
pub fn start(hub: &Arc<Hub>) {
    mgmt::register(Arc::new(ModelPanel));
    hub.register_rpc(Arc::new(ModelRpc));
    let hub = Arc::downgrade(hub);
    tokio::spawn(async move { loop {
        tokio::time::sleep(LOOK).await;
        let Some(hub) = hub.upgrade() else { return };
        let now = crate::hub::now_ms();
        let pros: Vec<String> = { let mut m = shown().lock().unwrap(); m.retain(|_, s| now.saturating_sub(s.at) < WATCH_MS); m.keys().cloned().collect() };
        for pro in pros {
            let p = pro.clone();
            let Ok(Ok(st)) = reach::apart(super::canonical::folder_of(&pro), move || async move { tokio::task::spawn_blocking(move || stamp(&p)).await }).await else { continue };
            // a file still being written is waited for: two looks must see the same
            let due = shown().lock().unwrap().get_mut(&pro).is_some_and(|s| { let rested = s.seen == st; s.seen = st.clone(); rested && !s.done.starts_with(&format!("{st}|")) });
            if due { publish(&hub, &pro).await }
        }
    } });
}

// ---- the change

/// The model file as the board will name it: KiCad's library's and the project's own as they are, any other copied into the project first
/// (never over another file).
fn bring(s: &Seen, path: &str, home: &Path) -> Result<(String, PathBuf), String> {
    let named = path.starts_with("${") || path.starts_with("kicad-embed://");
    let file = if named { s.look().find(path) } else { Some(PathBuf::from(path)).filter(|p| p.is_absolute() && p.is_file()) }.ok_or_else(|| format!("{path} is not on this machine"))?;
    if !pm::is_model(&file) { return Err(format!("{} is not a STEP or VRML model", file.file_name().unwrap_or_default().to_string_lossy())) }
    if std::fs::metadata(&file).map_or(0, |m| m.len()) > MAX_FILE { return Err("the model is over 100 MB".into()) }
    if named { return Ok((path.into(), file)) }
    if let Some(p) = pm::in_project(&file, &s.dir) { return Ok((p, file)) }
    let dir = s.dir.join(FOLDER);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // an upload's name has its key before it (files/attach.rs)
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let name = if file.starts_with(home.join("attachments")) { name.split_once('-').map_or(name.clone(), |x| x.1.to_string()) } else { name };
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "step"));
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    for n in 1..100 {
        let to = dir.join(format!("{}{}.{}", safe(stem), if n == 1 { String::new() } else { format!("-{n}") }, ext.to_ascii_lowercase()));
        if to.exists() { if std::fs::read(&to).is_ok_and(|b| b == bytes) { return Ok((pm::in_project(&to, &s.dir).ok_or("no path")?, to)) } continue }
        std::fs::write(&to, &bytes).map_err(|e| e.to_string())?;
        return Ok((pm::in_project(&to, &s.dir).ok_or("no path")?, to))
    }
    Err("the project already has 99 models of that name".into())
}
/// What a request makes of a row's parts: each one's models, and how a model was seated (null when it kept the footprint's own place).
type Change = (Vec<(String, Vec<ModelRef>)>, Value);
fn wanted(s: &Seen, how: &str, refs: &[String], path: &str, home: &Path, pro: &str, tools: &[stepglb::Mesher]) -> Result<Change, String> {
    let (pads, through) = pm::pads(&s.board);
    let none = vec![];
    let (mut out, mut said) = (vec![], Value::Null);
    let had = kept(home, pro);
    let file = if how == "set" { Some(bring(s, path, home)?) } else { None };
    let known = |r: &str| file.as_ref().filter(|(_, f)| s.env.library(f)).and_then(|(name, _)| pm::seat(s.part(r)?, name, &s.look()));
    let tris = match &file { Some((_, f)) if !refs.iter().all(|r| known(r).is_some()) => Some(pm::triangles(f, tools, &Cache::standard())?), _ => None };
    for r in refs {
        let f = s.part(r).ok_or_else(|| format!("{r} is not on the board"))?;
        let now = pm::shown(f);
        let spot = pm::target(f, pads.get(r).unwrap_or(&none));
        let ms = match how {
            "set" => {
                let (name, _) = file.as_ref().ok_or("no file")?;
                match (known(r), &tris, spot) {
                    (Some(m), _, _) => vec![m],
                    (_, Some(t), Some(spot)) => {
                        let (m, fit) = pm::fit(t, name, spot, through.contains(r)).ok_or("the model is empty")?;
                        said = json!({"model": fit.model.map(|v| (v * 100.0).round() / 100.0), "part": fit.part.map(|v| (v * 100.0).round() / 100.0), "ok": fit.ok});
                        vec![m]
                    }
                    _ => return Err(format!("{r}'s footprint has no outline to put a model on")),
                }
            }
            "turn" => { let spot = spot.ok_or("the footprint has no outline")?; if now.is_empty() { return Err(format!("{r} has no model to turn")) } said = had.get(r).map_or(Value::Null, |w| w["fit"].clone()); now.into_iter().map(|m| pm::quarter(m, spot)).collect() }
            _ => had.get(r).ok_or_else(|| format!("{r} has no earlier model kept"))?["was"].as_array().into_iter().flatten().filter_map(ref_of).collect(),
        };
        out.push((r.clone(), ms));
    }
    Ok((out, said))
}
/// KiCad's own model for every part it is offered to.
fn fill(s: &Seen) -> Vec<(String, Vec<ModelRef>)> {
    let (look, var, (pads, _)) = (s.look(), pm::library_var(&s.board), pm::pads(&s.board));
    s.board.footprints.iter().filter(|f| pm::real(f)).filter_map(|f| {
        let n = pads.get(&f.reference).map_or(0, Vec::len);
        let (g, faces) = pm::grade(f, n, &look);
        let o = pm::offer(f, "", g, faces, n, &look, &[], &var)?;
        Some((f.reference.clone(), vec![pm::seat(f, &o.path, &look)?]))
    }).collect()
}
/// A model as KiCad's API has it (`Footprint3DModel`; its offsets are mm in fields named nm).
fn raw(m: &ModelRef) -> Value {
    let v = |a: [f64; 3]| json!({"x_nm": a[0], "y_nm": a[1], "z_nm": a[2]});
    json!({"@type": "type.googleapis.com/kiapi.board.types.Footprint3DModel", "filename": m.path, "scale": v(m.scale), "rotation": v(m.rotate), "offset": v(m.offset), "visible": !m.hide, "opacity": m.opacity})
}
fn is_model_item(v: &Value) -> bool { v["@type"].as_str().is_some_and(|t| t.ends_with(".Footprint3DModel")) }
/// The board's footprints as KiCad gives them, with these models in place of theirs.
fn changed(items: &[Value], want: &[(String, Vec<ModelRef>)]) -> Result<Vec<Value>, String> {
    want.iter().map(|(r, ms)| {
        let mut it = items.iter().find(|i| i["reference_field"]["text"]["text"]["text"] == r.as_str()).cloned().ok_or_else(|| format!("KiCad's board has no {r}"))?;
        let mut inner: Vec<Value> = it["definition"]["items"].as_array().cloned().unwrap_or_default();
        inner.retain(|v| !is_model_item(v));
        inner.extend(ms.iter().map(raw));
        it["definition"]["items"] = json!(inner);
        Ok(it)
    }).collect()
}

async fn change(hub: &Arc<Hub>, client: u64, pro: &str, how: &'static str, p: &Value) -> Result<Value, String> {
    if crate::copy::on() { return Err("a hub on a copied log (BACKPLANE_COPY=1) writes no design".into()) }
    let refs = if how == "fill" { vec![] } else { refs_of(p)? };
    let path = p["path"].as_str().unwrap_or("").to_string();
    if how == "set" && path.is_empty() { return Err("path: the model to put on".into()) }
    let thread = crate::session::target_thread(client).or_else(|| p["thread"].as_str().filter(|t| !t.is_empty()).map(String::from)).ok_or("Open the board in a thread")?;
    let (home, q, cli, r2) = (hub.cfg.home.clone(), pro.to_string(), ipc::runtime(hub).await.cli, refs.clone());
    let (pcb, want, fit, was) = tokio::task::spawn_blocking(move || {
        let s = read(&q, &cli)?;
        let (want, fit) = if how == "fill" { (fill(&s), Value::Null) } else { wanted(&s, how, &r2, &path, &home, &q, &stepglb::machine(&home))? };
        if want.is_empty() { return Err("KiCad's library has no model for these parts".into()) }
        let r2: Vec<String> = want.iter().map(|w| w.0.clone()).collect();
        let was: Vec<(String, Vec<Value>)> = r2.iter().map(|r| (r.clone(), s.part(r).map(|f| f.models.iter().map(ref_json).collect()).unwrap_or_default())).collect();
        Ok::<_, String>((s.pcb, want, fit, was))
    }).await.map_err(|e| e.to_string())??;
    let ag = bomedit::agents().ok_or("the hub's agents are not running")?;
    let held = ag.has_doc(&thread, &pcb).await;
    let (ok, got) = ag.tool_kicad_ipc(&thread, &json!({"path": pcb, "type": "GetItems", "message": {"header": {"document": "$doc"}, "types": ["KOT_PCB_FOOTPRINT"]}})).await;
    if !ok { return Err(got["error"].as_str().unwrap_or("KiCad did not give the board's parts").into()) }
    let items = changed(got["message"]["items"].as_array().map(Vec::as_slice).unwrap_or_default(), &want)?;
    let refs: Vec<String> = want.iter().map(|w| w.0.clone()).collect();
    let message = match how { "set" | "fill" => "3D model of", "turn" => "3D model turned:", _ => "Earlier 3D model of" };
    let message = format!("{message} {}", refs.iter().take(12).cloned().collect::<Vec<_>>().join(", "));
    let op = json!({"ipc": {"type": "UpdateItems", "message": {"header": {"document": "$doc"}, "items": items}}});
    let (ok, r) = ag.tool_kicad_edit(&thread, &json!({"path": pcb, "ops": [op], "message": message, "show": false, "person_seen": true, "check": false})).await;
    if !held { ag.free_doc(&thread, &pcb).await }
    if !ok { return Err(r["error"].as_str().unwrap_or("KiCad did not take the model").into()) }
    let saved = r["saved"].as_str().is_some();
    if saved {
        // KiCad's word is not enough: the file is
        let (f, w) = (pcb.clone(), want.clone());
        let wrong = tokio::task::spawn_blocking(move || {
            let b = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| pcb3d::parse::board_footprints(&b))?;
            Ok::<_, String>(w.into_iter().filter(|(r, ms)| !b.footprints.iter().any(|f| f.reference == *r && same(&f.models, ms))).map(|x| x.0).collect::<Vec<_>>())
        }).await.map_err(|e| e.to_string())??;
        if !wrong.is_empty() { return Err(format!("KiCad saved the board, but the file does not show the model on {}", wrong.join(", "))) }
    }
    let (h2, q2, fit2) = (hub.cfg.home.clone(), pro.to_string(), fit.clone());
    tokio::task::spawn_blocking(move || keep(&h2, &q2, |m| for (r, was) in was {
        match how {
            "back" => { m.remove(&r); }
            // what the part had before the first of several changes stays what Put back gives
            _ => { let e = m.entry(r).or_insert_with(|| json!({"was": was})); e["fit"] = fit2.clone(); }
        }
    })).await.map_err(|e| e.to_string())??;
    Ok(json!({"changed": want.len(), "saved": saved, "unsaved": r["unsaved"], "format_upgrade": r["format_upgrade"], "fit": fit}))
}
fn refs_of(p: &Value) -> Result<Vec<String>, String> {
    let v: Vec<String> = p["refs"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).filter(|r| !r.is_empty() && r.len() <= 40).map(String::from).collect();
    if v.is_empty() || v.len() > 1000 { return Err("refs: the parts to change".into()) }
    Ok(v)
}
async fn request(hub: &Arc<Hub>, who: &Caller, method: &str, p: &Value) -> Result<Value, String> {
    let pro = embed::resolve_pro_apart(p["project"].as_str().unwrap_or("")).await?;
    let dir = Path::new(&pro).parent().and_then(|p| p.to_str()).unwrap_or("").to_string();
    if !super::known_root(hub, &dir, "").await { return Err("not in a project this hub knows".into()) }
    let how = match method {
        "mgmt.models.show" => {
            let refs = refs_of(p)?;
            let (q, r) = (pro.clone(), refs[0].clone());
            let look = tokio::task::spawn_blocking(move || {
                let s = read(&q, "").ok()?;
                let (at, half) = pm::place(s.part(&r)?, pm::pads(&s.board).0.get(&r).map_or(&[], Vec::as_slice));
                Some(json!({"at": at, "half": half, "back": s.part(&r)?.side == pcb3d::Side::Bottom}))
            }).await.ok().flatten();
            let mut v = xprobe::select(hub, &json!({"project": pro, "references": refs, "zoom": true, "quick": true})).await?;
            v["look"] = json!(look);
            return Ok(v)
        }
        "mgmt.models.set" => "set", "mgmt.models.fill" => "fill", "mgmt.models.turn" => "turn", _ => "back",
    };
    // a task of its own: a page that goes away does not leave KiCad half told, and the caller's stack is deep enough already
    let (h, client, q, p) = (hub.clone(), who.client, pro.clone(), p.clone());
    let r = tokio::spawn(async move { Box::pin(change(&h, client, &q, how, &p)).await }).await.map_err(|e| e.to_string())?;
    publish(hub, &pro).await;
    r
}
pub struct ModelRpc;
impl RpcHandler for ModelRpc {
    fn methods(&self) -> &'static [&'static str] { &["mgmt.models.show", "mgmt.models.set", "mgmt.models.fill", "mgmt.models.turn", "mgmt.models.back"] }
    fn call<'a>(&'a self, hub: &'a Arc<Hub>, who: &'a Caller, id: &'a Value, method: &'a str, p: &'a Value) -> Fut<'a, Vec<Value>> {
        Box::pin(async move { vec![match request(hub, who, method, p).await {
            Ok(v) => json!({"t":"reply","id":id,"ok":true,"result":v}),
            Err(e) => json!({"t":"reply","id":id,"ok":false,"error":e}),
        }] })
    }
}
