//! What the 3D view has to draw each part of a board with, and what could take its place (docs/kicad-models.md). A part's shape is the
//! model its footprint names; the grades, worst first:
//!   - `none`: the footprint names no model; `missing`: it names one that is not on this machine (either way the 3D view draws a box);
//!   - `simple`: the model has too few faces to show the part (`plain`);
//!   - `generic`: KiCad's library drew it for the package, not for this part; `own`: any other file.
//! A replacement comes from KiCad's library (the model of the footprint's own name, or the missing file under another folder), or from the
//! project's folder (a file named by the part number). `fit` seats a model that is not KiCad's: which way is up, turned and centred to the
//! footprint. It cannot tell which end pin 1 is at, and says how far the sizes are apart.
use super::pcb3d::{geom::{self, Pt, Ring}, models::{self, Cache, Env}, stream, Board, Footprint, ModelRef, Shape};
use super::glb::Tri3;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Grade { None, Missing, Simple, Generic, Own }
impl Grade {
    pub fn id(self) -> &'static str { match self { Grade::None => "none", Grade::Missing => "missing", Grade::Simple => "simple", Grade::Generic => "generic", Grade::Own => "own" } }
    /// Worth the person's look: the part is a box, or nearly one.
    pub fn poor(self) -> bool { self <= Grade::Simple }
}

/// The most faces a model may have and still be a plain solid: a cylinder has 3, a box 6. The plainest real parts of KiCad's library, a
/// disc or a drum on two leads, have 9 or 10.
pub const PLAIN: usize = 8;
/// Whether a model of so many faces is too simple for a part of `pads` pads: a plain solid, or fewer faces than a body and a face a pad.
pub fn plain(faces: usize, pads: usize) -> bool { faces <= PLAIN || faces < 6 + pads }

/// The faces of a model file: a STEP's own (`ADVANCED_FACE`, ISO 10303-42), a VRML's polygons (each ends in -1 in a `coordIndex`). None:
/// neither, or it has none to count.
pub fn faces(bytes: &[u8]) -> Option<usize> {
    let count = |w: &[u8], h: &[u8]| memchr::memmem::find_iter(h, w).count();
    let n = if bytes.starts_with(b"ISO-10303-21") { count(b"ADVANCED_FACE", bytes) + count(b"FACE_SURFACE", bytes) }
    else if bytes.starts_with(b"#VRML") {
        let mut n = 0;
        for at in memchr::memmem::find_iter(bytes, b"coordIndex") {
            let rest = &bytes[at..];
            let Some(open) = memchr::memchr(b'[', rest) else { continue };
            n += count(b"-1", &rest[open..memchr::memchr(b']', rest).unwrap_or(rest.len()).max(open)]);
        }
        n
    } else { 0 };
    (n > 0).then_some(n)
}
/// `faces` of a file, kept by its content.
fn faces_of(p: &Path) -> Option<usize> {
    static HAD: OnceLock<Mutex<HashMap<String, Option<usize>>>> = OnceLock::new();
    let key = models::key(p).ok()?;
    let had = HAD.get_or_init(Default::default);
    if let Some(n) = had.lock().unwrap().get(&key) { return *n }
    let n = faces(&std::fs::read(p).ok()?);
    let mut m = had.lock().unwrap();
    if m.len() > 20_000 { m.clear() }
    m.insert(key, n);
    n
}

/// A footprint that stands for a real part: not a test point, a hole, a mark or a jumper of bare copper, and it has an outline.
/// What is neither bought nor placed by a machine is no part either.
pub fn real(fp: &Footprint) -> bool {
    if fp.dnp || fp.unplaced || (fp.fab.is_empty() && fp.courtyard.is_empty()) { return false }
    let r = fp.reference.trim();
    let letters = r.trim_end_matches(|c: char| !c.is_ascii_alphabetic());
    if letters.is_empty() || letters.len() == r.len() { return false }
    let name = fp.name.to_ascii_lowercase();
    !matches!(letters.to_ascii_uppercase().as_str(), "TP" | "H" | "MH" | "FID" | "JP" | "NT" | "SJ" | "LOGO" | "G" | "REF")
        && !["testpoint", "mountinghole", "fiducial", "solderjumper", "nettie", "symbol:"].iter().any(|w| name.contains(w))
}

/// Where to look for models: the board's folder, KiCad's variables, the files the board carries.
pub struct Look<'a> { pub dir: &'a Path, pub env: &'a Env, pub embedded: &'a HashMap<String, PathBuf> }
impl Look<'_> { pub fn find(&self, raw: &str) -> Option<PathBuf> { models::resolve_in(raw, self.dir, self.env, self.embedded) } }

pub fn shown(fp: &Footprint) -> Vec<&ModelRef> { fp.models.iter().filter(|m| !m.hide && !m.path.trim().is_empty()).collect() }
/// A part's grade, and its models' faces when they could be counted. Several models are judged together: each adds its faces.
pub fn grade(fp: &Footprint, pads: usize, look: &Look) -> (Grade, Option<usize>) {
    let ms = shown(fp);
    if ms.is_empty() { return (Grade::None, None) }
    let found: Vec<PathBuf> = ms.iter().filter_map(|m| look.find(&m.path)).collect();
    if found.is_empty() { return (Grade::Missing, None) }
    let n = found.iter().map(|p| faces_of(p)).sum::<Option<usize>>();
    if n.is_some_and(|n| plain(n, pads)) { return (Grade::Simple, n) }
    (if found.iter().all(|p| look.env.library(p)) { Grade::Generic } else { Grade::Own }, n)
}

/// Letters and digits in lower case, as names are compared.
fn bare(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect() }
pub const EXT: [&str; 3] = ["step", "stp", "wrl"];
fn ext(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default() }
/// The model files of the project's folder, at most 4 folders down and 2000 of them.
pub fn project_files(dir: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, left: u8, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if out.len() >= 2000 { return }
            let (p, Ok(t)) = (e.path(), e.file_type()) else { continue };
            if e.file_name().to_string_lossy().starts_with('.') { continue }
            if t.is_dir() { if left > 0 { walk(&p, left - 1, out) } } else if t.is_file() && EXT.contains(&ext(&p).as_str()) { out.push(p) }
        }
    }
    let mut out = vec![];
    walk(dir, 4, &mut out);
    out.sort();
    out
}

/// What could take a model's place. `path`: as the board would write it.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer { pub path: String, pub file: PathBuf, pub from: &'static str, pub faces: Option<usize>, /** Found by the footprint's own name or the missing file's: where it sits is known. */ pub seated: bool }
/// Where one of KiCad's own models sits without working it out: at the origin when it has the footprint's name, where the missing one was
/// to be when it has that one's. None: it is another footprint's, and is seated like a file from elsewhere.
pub fn seat(fp: &Footprint, path: &str, look: &Look) -> Option<ModelRef> {
    let stem = |p: &str| { let p = p.replace('\\', "/"); let f = p.rsplit('/').next().unwrap_or("").to_string(); f.rsplit_once('.').map_or(f.clone(), |x| x.0.to_string()) };
    let name = stem(path);
    if let Some(m) = shown(fp).into_iter().find(|m| look.find(&m.path).is_none() && stem(&m.path) == name) { return Some(ModelRef { path: path.into(), ..m.clone() }) }
    (fp.name.rsplit(':').next() == Some(name.as_str())).then(|| ModelRef { path: path.into(), offset: [0.0; 3], scale: [1.0; 3], rotate: [0.0; 3], hide: false, opacity: 1.0 })
}
/// The best replacement found on this machine: the project's own file for the part number first, which is this very part; then, when the
/// part has no model, a missing one or a plain one, KiCad's for the footprint's name, the missing file's, or the part number.
pub fn offer(fp: &Footprint, mpn: &str, g: Grade, had: Option<usize>, pads: usize, look: &Look, files: &[PathBuf], var: &str) -> Option<Offer> {
    let now: Vec<PathBuf> = shown(fp).iter().filter_map(|m| look.find(&m.path)).collect();
    let part = bare(mpn);
    if part.len() >= 5 {
        let own = files.iter().filter(|f| !now.contains(f) && f.file_stem().is_some_and(|s| bare(&s.to_string_lossy()).contains(&part)));
        // of several, the one with the most to show
        if let Some((n, f)) = own.map(|f| (faces_of(f), f)).filter(|(n, _)| n.is_some_and(|n| !plain(n, pads))).max_by_key(|(n, _)| *n) {
            if let Some(path) = in_project(f, look.dir) { return Some(Offer { path, file: f.clone(), from: "project", faces: n, seated: false }) }
        }
    }
    if !g.poor() { return None }
    let (lib, name) = fp.name.split_once(':').unwrap_or(("", &fp.name));
    let mut named = vec![];
    if !lib.is_empty() { named.push(format!("{lib}.3dshapes/{name}")) }
    if g == Grade::Missing {
        for m in shown(fp) {
            let p = m.path.replace('\\', "/");
            let mut tail = p.rsplit('/');
            let (file, folder) = (tail.next().unwrap_or(""), tail.next().unwrap_or(""));
            let stem = file.rsplit_once('.').map_or(file, |x| x.0);
            if folder.ends_with(".3dshapes") { named.push(format!("{folder}/{stem}")) }
            named.extend(look.env.library_named(stem));
        }
    }
    named.extend(look.env.library_named(name));
    // KiCad names many connectors by their maker's number: taken only when one name alone has it
    if part.len() >= 7 {
        let by = look.env.library_where(&|n| bare(n).contains(&part));
        if by.len() == 1 { named.extend(by) }
    }
    for n in named {
        let path = format!("${{{var}}}/{n}.step");
        let Some(file) = look.find(&path) else { continue };
        let k = faces_of(&file);
        if now.contains(&file) || k.is_none_or(|k| plain(k, pads) || had.is_some_and(|h| k <= h)) { continue }
        return Some(Offer { seated: seat(fp, &path, look).is_some(), path, file, from: "library", faces: k })
    }
    None
}
/// A file of the project as a board names it, whatever the folder the project is in.
pub fn in_project(f: &Path, dir: &Path) -> Option<String> {
    let rel = f.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/");
    Some(format!("${{KIPRJMOD}}/{rel}"))
}
/// The variable this board already names KiCad's library with, else KiCad 10's.
pub fn library_var(b: &Board) -> String {
    let mut n: HashMap<&str, usize> = HashMap::new();
    for m in b.footprints.iter().flat_map(|f| &f.models) {
        if let Some(v) = m.path.trim().strip_prefix("${").and_then(|r| r.split_once('}')).map(|x| x.0).filter(|v| v.ends_with("3DMODEL_DIR") || *v == "KISYS3DMOD") { *n.entry(v).or_default() += 1 }
    }
    n.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map_or("KICAD10_3DMODEL_DIR".into(), |x| x.0.into())
}

// ---- seating a model

/// How a model was seated: its size as it stands (across, along, high), the part's on the footprint, and whether they agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit { pub model: [f64; 3], pub part: [f64; 2], pub ok: bool }
/// The part's body, and its body with its pads, in the frame a model is placed in: left, bottom, right, top, mm.
pub fn target(fp: &Footprint, pads: &[Ring]) -> Option<([f64; 4], [f64; 4])> {
    let place = stream::footprint_flat(fp);
    let span = |rs: &[Ring]| {
        let mut o = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in rs.iter().flatten() { let q = place(p[0], p[1]); o = [o[0].min(q[0]), o[1].min(q[1]), o[2].max(q[0]), o[3].max(q[1])]; }
        (o[2] > o[0] && o[3] > o[1]).then_some(o)
    };
    let mut rings = vec![];
    for s in if fp.fab.is_empty() { &fp.courtyard } else { &fp.fab } {
        // the line's middle is the body's edge, not the ink's
        let mut s = s.clone();
        if let Shape::Seg { w, .. } | Shape::Arc { w, .. } | Shape::Circle { w, .. } | Shape::Poly { w, .. } = &mut s { *w = w.min(2e-6) }
        geom::shape_rings(&s, 0.0, &mut rings)
    }
    let body = span(&rings)?;
    let all = span(pads).map_or(body, |p| [body[0].min(p[0]), body[1].min(p[1]), body[2].max(p[2]), body[3].max(p[3])]);
    Some((body, all))
}
/// Where a part is on the 3D board, for a camera: its middle (mm, y up) and half its reach.
pub fn place(fp: &Footprint, pads: &[Ring]) -> ([f64; 2], f64) {
    let mut rings: Vec<Ring> = pads.to_vec();
    for s in if fp.fab.is_empty() { &fp.courtyard } else { &fp.fab } { geom::shape_rings(s, 0.0, &mut rings) }
    let mut o = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in rings.iter().flatten() { o = [o[0].min(p[0]), o[1].min(p[1]), o[2].max(p[0]), o[3].max(p[1])]; }
    if o[2] < o[0] { return ([fp.at.x, -fp.at.y], 1.0) }
    ([(o[0] + o[2]) / 2.0, -(o[1] + o[3]) / 2.0], ((o[2] - o[0]).hypot(o[3] - o[1]) / 2.0).max(0.5))
}
/// The size of `ts` placed by `m`: its least and greatest corner.
fn bounds(ts: &[Tri3], m: &ModelRef) -> ([f64; 3], [f64; 3]) {
    let at = stream::model_place(m);
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for t in ts { for p in [t.a, t.b, t.c] { let q = at(p); for k in 0..3 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]) } } }
    (lo, hi)
}
/// How far `v` is outside `a`..`b`, as a share of `b`.
fn off(v: f64, a: f64, b: f64) -> f64 { ((a - v).max(v - b).max(0.0)) / b.max(0.1) }
/// The most a model's side may differ from the part's before it is likely another package.
const APART: f64 = 0.25;
/// Seats a model on a footprint: of the ways makers draw one (up along z, or along y or x) and its quarter turn, the first whose sides are
/// between the body's and the body's with its pads, or the nearest to it; centred there; standing on the board, unless pins go through
/// (`through`) and the file itself says how deep. `path`: as the board will name it.
pub fn fit(ts: &[Tri3], path: &str, (body, all): ([f64; 4], [f64; 4]), through: bool) -> Option<(ModelRef, Fit)> {
    if ts.is_empty() { return None }
    let (bw, bl, aw, al) = (body[2] - body[0], body[3] - body[1], all[2] - all[0], all[3] - all[1]);
    let mut best: Option<(f64, ModelRef, [f64; 3], [f64; 3])> = None;
    for up in [[0.0, 0.0], [90.0, 0.0], [0.0, 90.0]] {
        for z in [0.0, 90.0] {
            let m = ModelRef { path: path.into(), offset: [0.0; 3], scale: [1.0; 3], rotate: [if up[0] > 0.0 { -90.0 } else { 0.0 }, if up[1] > 0.0 { -90.0 } else { 0.0 }, z], hide: false, opacity: 1.0 };
            let (lo, hi) = bounds(ts, &m);
            let miss = off(hi[0] - lo[0], bw, aw).max(off(hi[1] - lo[1], bl, al));
            // another way must be clearly better than one before it: the file's own is the likeliest
            if best.as_ref().is_none_or(|b| miss + 0.1 < b.0) { best = Some((miss, m, lo, hi)) }
        }
    }
    let (miss, mut m, lo, hi) = best?;
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    // a side nearer the pads' reach than the body's holds the leads too: it is centred on both
    let mid = |k: usize| { let (b, a) = (body[k + 2] - body[k], all[k + 2] - all[k]); let t = if (size[k] - a).abs() < (size[k] - b).abs() { all } else { body }; (t[k] + t[k + 2]) / 2.0 };
    let deep = through && lo[2] < -0.2 && hi[2] > 0.0;
    m.offset = [mid(0) - (lo[0] + hi[0]) / 2.0, mid(1) - (lo[1] + hi[1]) / 2.0, if deep { 0.0 } else { -lo[2] }].map(|v| (v * 1e4).round() / 1e4);
    Some((m, Fit { model: size, part: [aw, al], ok: miss <= APART }))
}
/// The same model turned a quarter more about the part's middle, for a pin 1 at the wrong end.
pub fn quarter(m: &ModelRef, (body, _): ([f64; 4], [f64; 4])) -> ModelRef {
    let c = [(body[0] + body[2]) / 2.0, (body[1] + body[3]) / 2.0];
    let mut t = m.clone();
    // KiCad turns a model by minus its angle, so a quarter more takes (x, y) to (y, -x)
    t.rotate[2] = (m.rotate[2] + 90.0).rem_euclid(360.0);
    let d = [m.offset[0] - c[0], m.offset[1] - c[1]];
    t.offset = [c[0] + d[1], c[1] - d[0], m.offset[2]].map(|v| (v * 1e4).round() / 1e4);
    t
}
/// A model file's triangles, converted now if they are not kept.
pub fn triangles(file: &Path, tools: &[super::stepglb::Mesher], cache: &Cache) -> Result<Vec<Tri3>, String> {
    let key = models::key(file).map_err(|e| e.to_string())?;
    if cache.lookup(&key).is_none() {
        models::convert(cache, vec![(key.clone(), file.to_path_buf())], tools, &std::sync::atomic::AtomicBool::new(false), &|_: &str, _| {});
    }
    let glb = cache.lookup(&key).ok_or("the model was not converted")??;
    super::glb::tris(&std::fs::read(glb).map_err(|e| e.to_string())?).map_err(|_| "the model has too many faces to place".into())
}
/// Whether a file's bytes are a model KiCad reads.
pub fn is_model(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 16];
    let n = std::fs::File::open(p).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    match ext(p).as_str() { "step" | "stp" => head[..n].starts_with(b"ISO-10303-21"), "wrl" => head[..n].starts_with(b"#VRML"), _ => false }
}
/// Each part's pads, as rings on the board, by reference; and the parts with a pad that goes through.
pub fn pads(b: &Board) -> (HashMap<String, Vec<Ring>>, std::collections::HashSet<String>) {
    let (mut of, mut through): (HashMap<String, Vec<Ring>>, std::collections::HashSet<String>) = Default::default();
    for p in b.pads.iter().filter(|p| !p.reference.is_empty()) {
        let mut r = vec![];
        for s in &p.shapes { geom::shape_rings(s, 0.0, &mut r) }
        // a pad of several shapes is one pad: its corners in one ring, for its reach
        of.entry(p.reference.clone()).or_default().push(r.into_iter().flatten().collect::<Vec<Pt>>());
        if p.drill.is_some() { through.insert(p.reference.clone()); }
    }
    (of, through)
}

#[cfg(test)]
#[path = "partmodels_tests.rs"]
mod tests;
