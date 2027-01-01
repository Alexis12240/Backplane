//! A circuit that runs while a hand works its parts (docs/kicad-sim.md, "Parts that are worked"). The netlist of a case (acts.rs `live`) runs in the
//! ngspice library of the KiCad in use, at the pace of the clock on the wall, and where each part stands is given to it at every step through a source
//! it asks us for (ngspice's `external` source). What charges keeps its charge: nothing is worked out ahead or starts over.
//!
//! The library runs in a process of its own (`backplane-hub --live-sim`), for what it does on a fatal error is to end its process. That process reads one
//! JSON line (`Job`), then `set N TO` lines, and writes a JSON line per picture; the end of its input ends it.
use serde_json::{json, Value};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicU64, Ordering::Relaxed}, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const FLAG: &str = "--live-sim";
/// The longest step, s: a press is taken up within it. And how long one run goes on, s.
pub const STEP: f64 = 0.01;
pub const LONG: f64 = 1800.0;
/// The least time between two pictures.
const PICTURE: Duration = Duration::from_millis(33);
/// How far the circuit may fall behind the wall before its own time is let run slower, s.
const BEHIND: f64 = 0.25;

/// ngspice's library in a KiCad (its root folder): beside KiCad's own libraries on each system.
pub fn library(root: &Path) -> Option<PathBuf> {
    ["lib/libngspice.so.0", "lib/libngspice.so", "bin/ngspice.dll", "bin/libngspice-0.dll", "Contents/PlugIns/sim/libngspice.0.dylib", "Contents/Frameworks/libngspice.0.dylib", "KiCad.app/Contents/PlugIns/sim/libngspice.0.dylib"].iter().map(|f| root.join(f)).find(|f| f.is_file())
}

// ---- the process

#[repr(C)] struct VecValue { name: *const c_char, real: f64, imag: f64, scale: bool, complex: bool }
#[repr(C)] struct VecValues { count: c_int, index: c_int, of: *const *const VecValue }
type Said = unsafe extern "C" fn(*const c_char, c_int, *mut c_void) -> c_int;
type Exit = unsafe extern "C" fn(c_int, bool, bool, c_int, *mut c_void) -> c_int;
type Data = unsafe extern "C" fn(*const VecValues, c_int, c_int, *mut c_void) -> c_int;
type InitData = unsafe extern "C" fn(*const c_void, c_int, *mut c_void) -> c_int;
type Running = unsafe extern "C" fn(bool, c_int, *mut c_void) -> c_int;
type Source = unsafe extern "C" fn(*mut f64, f64, *const c_char, c_int, *mut c_void) -> c_int;
type Init = unsafe extern "C" fn(Said, Said, Exit, Data, InitData, Running, *mut c_void) -> c_int;
type Sync = unsafe extern "C" fn(f64, *mut f64, f64, c_int, c_int, c_int, *mut c_void) -> c_int;
type InitSync = unsafe extern "C" fn(Source, *const c_void, Sync, *mut c_int, *mut c_void) -> c_int;
type Circuit = unsafe extern "C" fn(*const *const c_char) -> c_int;
type Command = unsafe extern "C" fn(*const c_char) -> c_int;

/// Where each part stands, as bits of an f64.
static STANDS: OnceLock<Vec<AtomicU64>> = OnceLock::new();
static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
/// The chips that run a program, and the screens on them (chips.rs).
static CHIPS: Mutex<Option<super::chips::Chips>> = Mutex::new(None);

/// What a run keeps from one step to the next.
struct Clock { /** the wall when the circuit's time was `from` */ wall: Instant, from: f64, /** the names asked for, and where each is among the vectors */ read: Vec<String>, at: Vec<usize>,
    /** the last picture: when, at what time of the circuit, and since then the sums for the means */ shown: Instant, then: f64, sums: Vec<f64>, before: f64, last: Vec<f64> }

unsafe extern "C" fn said(text: *const c_char, _: c_int, _: *mut c_void) -> c_int {
    let t = if text.is_null() { return 0 } else { unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned() };
    let low = t.to_ascii_lowercase();
    if ["error", "too small", "singular", "no such", "can't find", "unknown", "aborted"].iter().any(|w| low.contains(w)) { let mut e = ERRORS.lock().unwrap(); if e.len() < 8 { e.push(t.trim_start_matches("stderr ").trim_start_matches("stdout ").to_string()) } }
    0
}
unsafe extern "C" fn quiet(_: *const c_char, _: c_int, _: *mut c_void) -> c_int { 0 }
unsafe extern "C" fn exit(_: c_int, _: bool, _: bool, _: c_int, _: *mut c_void) -> c_int { failed(); std::process::exit(1) }
unsafe extern "C" fn begun(_: *const c_void, _: c_int, _: *mut c_void) -> c_int { 0 }
unsafe extern "C" fn running(_: bool, _: c_int, _: *mut c_void) -> c_int { 0 }
/// Where a part stands, asked for by its source's name: `vactl3`.
unsafe extern "C" fn stands(to: *mut f64, t: f64, name: *const c_char, _: c_int, _: *mut c_void) -> c_int {
    let n = unsafe { CStr::from_ptr(name) }.to_string_lossy().to_ascii_lowercase();
    if let Some(n) = n.strip_prefix("vchip").and_then(|n| n.parse::<usize>().ok()) { unsafe { *to = CHIPS.lock().unwrap().as_ref().map_or(0.0, |c| c.drive(n, t)) } return 0 }
    let v = n.trim_start_matches("vactl").parse::<usize>().ok().and_then(|n| STANDS.get()?.get(n)).map_or(0.0, |v| f64::from_bits(v.load(Relaxed)));
    unsafe { *to = v }
    0
}
/// A step is done (`place` 0) and the next is `step` long: the chips run that far, and it ends sooner where a pin of theirs changes. Elsewhere
/// (`place` 1) ngspice asks if a step is to be done over, which it knows best.
unsafe extern "C" fn sync(t: f64, step: *mut f64, _: f64, over: c_int, _: c_int, place: c_int, _: *mut c_void) -> c_int {
    if place != 0 { return over }
    if let Some(chips) = CHIPS.lock().unwrap().as_mut().filter(|c| !c.is_empty()) {
        let clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(y) = clock.as_ref().and_then(|c| c.last.get(1..)) { unsafe { *step = chips.run(t, *step, y) } }
    }
    0
}
fn failed() {
    let mut why = ERRORS.lock().unwrap_or_else(|e| e.into_inner()).clone(); why.dedup();
    out(&json!({"error": if why.is_empty() { "the simulator stopped".to_string() } else { why.join("; ").chars().take(400).collect() }}));
}
/// (the hub is gone when it cannot be told: nothing to run for)
fn out(v: &Value) { let mut o = std::io::stdout().lock(); if writeln!(o, "{v}").and_then(|()| o.flush()).is_err() { std::process::exit(0) } }

unsafe extern "C" fn step(all: *const VecValues, _: c_int, _: c_int, _: *mut c_void) -> c_int {
    let row: &[*const VecValue] = unsafe { let a = &*all; std::slice::from_raw_parts(a.of, a.count.max(0) as usize) };
    let mut held = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(c) = held.as_mut() else { return 0 };
    if c.at.is_empty() {
        let names: Vec<String> = row.iter().map(|v| unsafe { CStr::from_ptr((**v).name) }.to_string_lossy().to_ascii_lowercase()).collect();
        for r in &c.read {
            match names.iter().position(|n| n == r) { Some(i) => c.at.push(i), None => { out(&json!({"error": format!("the simulator does not answer {r}")})); std::process::exit(1) } }
        }
        c.wall = Instant::now(); c.shown = c.wall - PICTURE;
    }
    let y: Vec<f64> = c.at.iter().map(|i| unsafe { (*row[*i]).real }).collect();
    let t = y[0];
    // what went by since the step before, evenly
    if c.last.len() == y.len() { let d = t - c.before; if d > 0.0 { for i in 0..y.len() { c.sums[i] += d * (y[i] + c.last[i]) / 2.0 } } } else { c.sums = vec![0.0; y.len()]; c.then = t }
    c.before = t; c.last = y;
    // the wall's pace; a circuit that cannot keep it runs slower instead of ever farther behind
    let due = t - c.from;
    let gone = c.wall.elapsed().as_secs_f64();
    if due > gone { std::thread::sleep(Duration::from_secs_f64((due - gone).min(0.1))) } else if gone - due > BEHIND { c.wall = Instant::now(); c.from = t }
    let since = c.shown.elapsed();
    if since >= PICTURE {
        let d = t - c.then;
        let mean: Vec<f64> = if d > 0.0 { c.sums.iter().map(|s| sig(s / d)).collect() } else { c.last.iter().map(|v| sig(*v)).collect() };
        let mut told = json!({"t": sig(t), "pace": sig((d / since.as_secs_f64()).min(1.0)), "y": c.last[1..].iter().map(|v| sig(*v)).collect::<Vec<_>>(), "mean": mean[1..]});
        if let Some(chips) = CHIPS.lock().unwrap().as_ref().filter(|c| !c.is_empty()) { told["chips"] = chips.told() }
        out(&told);
        c.shown = Instant::now(); c.then = t; c.sums.fill(0.0);
    }
    0
}
fn sig(v: f64) -> f64 { if v.is_finite() { super::copper::sig(v) } else { 0.0 } }

/// `backplane-hub --live-sim`.
pub fn main() -> i32 {
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() { return 2 }
    let Ok(job) = serde_json::from_str::<Value>(&line) else { return 2 };
    let texts = |k: &str| -> Vec<String> { job[k].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect() };
    let _ = STANDS.set(job["at"].as_array().into_iter().flatten().map(|v| AtomicU64::new(v.as_f64().unwrap_or(0.0).to_bits())).collect());
    std::thread::spawn(|| {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            let mut w = l.split_whitespace();
            if let (Some("set"), Some(n), Some(to)) = (w.next(), w.next().and_then(|n| n.parse::<usize>().ok()), w.next().and_then(|v| v.parse::<f64>().ok())) {
                if let Some(p) = STANDS.get().and_then(|s| s.get(n)) { p.store(to.clamp(0.0, 1.0).to_bits(), Relaxed) }
            }
        }
        std::process::exit(0);
    });
    *CHIPS.lock().unwrap() = Some(super::chips::Chips::new(&job["chips"]));
    let now = Instant::now();
    let read = std::iter::once("time".to_string()).chain(texts("read").into_iter().map(|r| r.to_ascii_lowercase())).collect::<Vec<_>>();
    let saved: Vec<String> = read[1..].iter().map(|r| if r.ends_with("#branch") { format!("i({})", r.trim_end_matches("#branch")) } else { format!("v({r})") }).collect();
    *CLOCK.lock().unwrap() = Some(Clock { wall: now, from: 0.0, read, at: vec![], shown: now, then: 0.0, sums: vec![], before: 0.0, last: vec![] });
    let file = PathBuf::from(job["library"].as_str().unwrap_or(""));
    let run = || -> Result<(), String> {
        let lib = super::dl::Lib::open(&file).ok_or_else(|| format!("{} does not open", file.display()))?;
        // SAFETY: the signatures are those of ngspice's sharedspice.h, and the library is never unloaded.
        unsafe {
            let (init, start, circuit, command) = (lib.get::<Init>(c"ngSpice_Init"), lib.get::<InitSync>(c"ngSpice_Init_Sync"), lib.get::<Circuit>(c"ngSpice_Circ"), lib.get::<Command>(c"ngSpice_Command"));
            let (Some(init), Some(start), Some(circuit), Some(command)) = (init, start, circuit, command) else { return Err("this KiCad's simulator cannot be worked while it runs".into()) };
            let tell = |t: &str| CString::new(t).map(|t| command(t.as_ptr())).unwrap_or(1);
            init(said, quiet, exit, step, begun, running, std::ptr::null_mut());
            let mut id: c_int = 0;
            start(stands, std::ptr::null(), sync, &mut id, std::ptr::null_mut());
            for m in texts("models") { tell(&format!("codemodel '{m}'")); }
            ERRORS.lock().unwrap().clear(); // (a code model it has already)
            let mut lines = texts("lines");
            let end = lines.pop().unwrap_or_default();
            lines.extend(saved.chunks(20).map(|c| format!(".save {}", c.join(" "))));
            lines.push(end);
            let c: Vec<CString> = lines.iter().map(|l| CString::new(l.replace('\0', "")).unwrap_or_default()).collect();
            let p: Vec<*const c_char> = c.iter().map(|l| l.as_ptr()).chain([std::ptr::null()]).collect();
            if circuit(p.as_ptr()) != 0 { return Err(String::new()) }
            tell("run");
        }
        Ok(())
    };
    match run() {
        // (a run that ended before its time failed)
        Ok(()) if CLOCK.lock().unwrap().as_ref().is_some_and(|c| c.before >= LONG * 0.999) => { out(&json!({"over": true})); 0 }
        Ok(()) => { failed(); 1 }
        Err(e) if e.is_empty() => { failed(); 1 }
        Err(e) => { out(&json!({"error": e})); 1 }
    }
}

// ---- the hub's side

struct Session { case: Value, tell: tokio::sync::mpsc::UnboundedSender<String>, now: tokio::sync::watch::Receiver<Arc<Value>>, /** where each part stands */ at: Mutex<Vec<f64>>, asked: Mutex<Instant>, end: tokio::sync::Notify }
use std::sync::Arc;
fn sessions() -> &'static Mutex<std::collections::HashMap<String, Arc<Session>>> { static ALL: OnceLock<Mutex<std::collections::HashMap<String, Arc<Session>>>> = OnceLock::new(); ALL.get_or_init(Default::default) }
/// How long a circuit runs on with nobody looking.
const ALONE: Duration = Duration::from_secs(60); // (a window that draws its first 3D without a graphics card is away for 20 s and more)

/// The case at a picture's numbers (`y`, in the order of its `read`).
fn at(case: &Value, y: &Value) -> Value {
    let l = &case["live"];
    let of = |i: &Value| i.as_u64().and_then(|i| y[i as usize].as_f64()).unwrap_or(0.0);
    json!({"lamps": case["lamps"], "nets": l["nets"].as_array().into_iter().flatten().map(|n| (n[0].as_str().unwrap_or("").to_string(), json!(of(&n[1])))).collect::<serde_json::Map<_, _>>(),
        "pads": l["pads"].as_array().into_iter().flatten().map(|p| json!([p[0], p[1], of(&p[2]) * p[3].as_f64().unwrap_or(1.0)])).collect::<Vec<_>>()})
}
/// How the renderer shows a part whose work cannot be seen from outside it, below 0 where a lamp's light is above it: -3 a fault (a fuse that has
/// melted, a regulator too hot to go on), -2 past a limit (a regulator that gives no more, a resistor with more watts than it bears), -1 at work, 0 at rest.
fn shown(what: &str, n: f64) -> f64 { match what { "open" if n > 0.5 => -3.0, "arm" if n > 0.5 => -1.0, "tone" if n > 0.0 => -1.0, "rpm" if n.abs() > 1.0 => -1.0, "reg" if n > 2.5 => -3.0, "reg" if n > 1.5 => -2.0, "charge" | "load" if n != 0.0 => -2.0, "rail" if n.abs() > 0.5 => -1.0, "out" if n > 0.5 => -1.0, "reg" if n > 0.5 => -1.0, "diode" | "bjt" | "fet" if n != 0.0 => -1.0, _ => 0.0 } }
/// What the window is told of a picture: the volts of each net, the most amps through each part, and how bright each lamp is. A lamp's light is its
/// mean since the picture before, as an eye sees one that flickers (the Talbot-Plateau law).
fn told(case: &Value, seq: u64, v: &Value) -> Value {
    if v["error"].is_string() || v["over"] == true { let mut v = v.clone(); v["seq"] = json!(seq); return v }
    let (now, mean) = (at(case, &v["y"]), at(case, &v["mean"]));
    // (a pin that a program switches is read as a meter would, by its mean: the instant says on or off by chance)
    let read = if v["chips"].as_object().is_some_and(|c| !c.is_empty()) { &mean } else { &now };
    let parts: serde_json::Map<String, Value> = super::cases::refs(read).into_iter().map(|r| { let a = super::cases::amps(read, &r); (r, json!(sig(a))) }).collect();
    let lights: serde_json::Map<String, Value> = super::cases_run::lit(&mean).into_iter().map(|(r, l)| (r, json!(sig(l)))).collect();
    let mut lights = lights;
    let mut answers = serde_json::Map::new();
    for a in case["live"]["answers"].as_array().into_iter().flatten() {
        let (r, what) = (a[0].as_str().unwrap_or(""), a[1].as_str().unwrap_or(""));
        let y = |i: &Value| i.as_u64().and_then(|i| v["y"][i as usize].as_f64()).unwrap_or(0.0);
        // (how hot a part is goes with what else it says)
        if what == "degc" { answers.entry(r).or_insert_with(|| json!({}))["degc"] = json!(sig(y(&a[2]))); continue }
        if what == "load" {
            let watts: f64 = now["pads"].as_array().into_iter().flatten().filter(|p| p[0].as_str().and_then(|p| p.rsplit_once('.')).is_some_and(|p| p.0 == r)).map(|p| p[2].as_f64().unwrap_or(0.0) * now["nets"][p[1].as_str().unwrap_or("")].as_f64().unwrap_or(0.0)).sum();
            let most = a[3].as_f64().unwrap_or(0.0);
            let over = most > 0.0 && watts > most;
            if over { answers.insert(r.into(), json!({"is": what, "at": 1.0, "watts": sig(watts), "most": most})); }
            lights.insert(r.into(), json!(shown(what, f64::from(over)))); continue
        }
        if what == "charge" {
            let (volts, most) = (y(&a[2][0]) - y(&a[2][1]), a[3].as_f64().unwrap_or(0.0));
            let n = super::acts::charge(volts, most, a[4] == true);
            if n != 0.0 || a[5] == true { answers.insert(r.into(), json!({"is": what, "at": n, "volts": sig(volts.abs()), "most": most})); }
            lights.insert(r.into(), json!(shown(what, n))); continue
        }
        let mut n = y(&a[2]);
        if a[2].is_array() {
            // (a lamp is told by its light)
            if lights.contains_key(r) { continue }
            let (k, sign, amps) = (a[3].as_f64().unwrap_or(0.0), a[4].as_f64().unwrap_or(1.0), super::cases::amps(&now, r));
            let (first, low) = (y(&a[2][0]), y(&a[2][a[2].as_array().map_or(0, Vec::len) - 1]));
            let out = sign * (first - low);
            n = if what == "diode" { super::acts::diode(out, amps, k) } else { super::acts::transistor(what == "bjt", out, sign * (y(&a[2][1]) - low), amps, k) };
            answers.insert(r.into(), json!({"is": what, "at": n, "volts": sig(out.abs()), "amps": sig(amps)}));
        } else { let e = answers.entry(r).or_insert_with(|| json!({})); e["is"] = json!(what); e["at"] = json!(sig(n)); }
        // (the halves of a part, U3A and U3B, are one body: it shows the more that either says)
        let body = super::acts::body(what, r);
        let had = lights.get(body).and_then(Value::as_f64).unwrap_or(0.0);
        lights.insert(body.into(), json!(shown(what, n).min(had)));
    }
    // the chips that run a program, and the screens
    let mut screens = serde_json::Map::new();
    for (r, c) in v["chips"].as_object().into_iter().flatten() {
        let mut c = c.clone();
        if let Some(dots) = c.as_object_mut().and_then(|c| c.remove("dots")) { screens.insert(r.clone(), json!({"dots": dots, "level": c["level"]})); }
        // (a pin with more current than it bears)
        let most = now["pads"].as_array().into_iter().flatten().filter(|p| case["live"]["chips"].as_array().into_iter().flatten().any(|x| x["ref"] == r.as_str() && x["pads"].as_array().is_some_and(|l| l.contains(&p[0])))).map(|p| p[2].as_f64().unwrap_or(0.0).abs()).fold(0.0, f64::max);
        if most > super::chips::PIN_MOST { c["amps"] = json!(sig(most)); c["most"] = json!(super::chips::PIN_MOST) }
        lights.insert(r.clone(), json!(if c["at"] == 3 { -3.0 } else if most > super::chips::PIN_MOST { -2.0 } else if c["at"] == 0 { 0.0 } else { -1.0 }));
        answers.insert(r.clone(), c);
    }
    let lamps: Vec<&Value> = case["lamps"].as_array().into_iter().flatten().map(|l| &l["ref"]).collect();
    json!({"screens": screens, "answers": answers, "lamps": lamps, "seq": seq, "t": v["t"], "pace": v["pace"], "nets": read["nets"], "parts": parts, "lights": lights})
}

/// Starts the circuit of a case in place of the one that ran in its project.
async fn start(pro: &str, case: Value, kicad: &str) -> Result<Arc<Session>, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let l = &case["live"];
    if !l["lines"].is_array() { return Err("this case was simulated before parts could be worked: run it again".into()) }
    let library = library(Path::new(kicad)).ok_or("this KiCad has no simulator that can be worked while it runs")?;
    // (beside the library, and on Windows in KiCad's `lib`)
    let models: Vec<PathBuf> = library.parent().map(|d| d.join("ngspice")).into_iter().chain([Path::new(kicad).join("lib").join("ngspice")]).find_map(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "cm")).collect();
    let stands: Vec<f64> = l["acts"].as_array().into_iter().flatten().map(|a| a["at"].as_f64().unwrap_or(0.0)).collect();
    let job = json!({"library": library, "models": models, "lines": l["lines"], "read": l["read"], "at": stands, "chips": l["chips"]});
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = crate::proc::tokio_cmd(crate::proc::Kind::Local, exe);
    c.arg(FLAG).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).kill_on_drop(true);
    // (its models are named from the project's folder)
    if let Some(d) = Path::new(pro).parent() { c.current_dir(d); }
    let mut child = c.spawn().map_err(|e| format!("the simulator did not start: {e}"))?;
    let (mut to, from) = (child.stdin.take().ok_or("no way in")?, child.stdout.take().ok_or("no way out")?);
    to.write_all(format!("{job}\n").as_bytes()).await.map_err(|e| e.to_string())?;
    let (tell, mut said) = tokio::sync::mpsc::unbounded_channel::<String>();
    let (seen, now) = tokio::sync::watch::channel(Arc::new(json!({"seq": 0})));
    let me = Arc::new(Session { case, tell, now, at: Mutex::new(stands), asked: Mutex::new(Instant::now()), end: Default::default() });
    let (s, pro) = (me.clone(), pro.to_string());
    tokio::spawn(async move {
        let (mut lines, mut seq) = (tokio::io::BufReader::new(from).lines(), 0);
        let mut failed = false;
        let mut look = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                l = lines.next_line() => {
                    let v = match l { Ok(Some(l)) => serde_json::from_str::<Value>(&l).unwrap_or_default(), _ => json!({"error": "the simulator stopped"}) };
                    let over = v["error"].is_string() || v["over"] == true;
                    seq += 1; let _ = seen.send(Arc::new(told(&s.case, seq, &v)));
                    if over { failed = v["error"].is_string(); if failed { eprintln!("live simulation ended: {}", v["error"].as_str().unwrap_or("")) } break }
                }
                Some(l) = said.recv() => { if to.write_all(l.as_bytes()).await.is_err() { break } }
                () = s.end.notified() => break,
                _ = look.tick() => if s.asked.lock().unwrap().elapsed() > ALONE { eprintln!("live simulation ended: nobody has looked for {} s", ALONE.as_secs()); break },
            }
        }
        let _ = child.kill().await;
        // (why it failed is there for who asks a little later)
        if failed { let _ = tokio::time::timeout(ALONE, s.end.notified()).await; }
        let mut all = sessions().lock().unwrap();
        if all.get(&pro).is_some_and(|x| Arc::ptr_eq(x, &s)) { all.remove(&pro); }
    });
    Ok(me)
}
fn end(pro: &str) { if let Some(s) = sessions().lock().unwrap().remove(pro) { s.end.notify_one() } }

/// `mgmt.power.live`: `do: "start"` runs the circuit of a kept case and answers what stands still in its picture; `"set"` puts a part (`n`) `to` where a
/// hand has it, and `"next"` waits for the picture after `since`, both answering a picture; `"stop"` ends it.
pub async fn request(pro: &str, p: &Value, case: impl FnOnce() -> Result<(Value, Value), String> + Send + 'static, kicad: String) -> Result<Value, String> {
    let me = || sessions().lock().unwrap().get(pro).cloned().ok_or_else(|| "over".to_string());
    match p["do"].as_str().unwrap_or("") {
        "start" => {
            end(pro);
            let (case, picture) = tokio::task::spawn_blocking(case).await.map_err(|e| e.to_string())??;
            let s = start(pro, case, &kicad).await?;
            sessions().lock().unwrap().insert(pro.to_string(), s);
            Ok(picture)
        }
        "stop" => { end(pro); Ok(json!({})) }
        what @ ("set" | "next") => {
            let s = me()?;
            *s.asked.lock().unwrap() = Instant::now();
            if what == "set" {
                let (n, to) = (p["n"].as_u64().ok_or("n is missing")? as usize, p["to"].as_f64().filter(|t| t.is_finite()).ok_or("to is missing")?.clamp(0.0, 1.0));
                *s.at.lock().unwrap().get_mut(n).ok_or("no such part")? = to;
                let _ = s.tell.send(format!("set {n} {to}\n"));
                return Ok(json!({"at": *s.at.lock().unwrap()}))
            }
            let since = p["since"].as_u64().unwrap_or(0);
            let mut now = s.now.clone();
            let _ = tokio::time::timeout(Duration::from_secs(3), now.wait_for(|v| v["seq"].as_u64().unwrap_or(0) > since)).await;
            let mut v = (**s.now.borrow()).clone();
            v["at"] = json!(*s.at.lock().unwrap());
            Ok(v)
        }
        _ => Err("do is start, set, next or stop".into()),
    }
}

#[cfg(test)]
#[path = "livesim_tests.rs"]
mod tests;
