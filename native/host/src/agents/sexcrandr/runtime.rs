//! Companion binary, compiled asset, and scene-prep Python resolution for SexyRendr (`sexcrandr`).
use crate::proc::{tokio_cmd, Kind};
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    time::timeout,
};

#[derive(Clone, Debug)]
pub struct Installation {
    pub bin: PathBuf,
    pub assets: PathBuf,
    pub prep_cli: Option<PathBuf>,
    pub is_wgpu: bool,
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "backplane-sexcrandr.exe"
    } else {
        "backplane-sexcrandr"
    }
}

fn dev_exe_name() -> &'static str {
    if cfg!(windows) {
        "sexcrandr.exe"
    } else {
        "sexcrandr"
    }
}

/// Find the companion `backplane-sexcrandr` binary beside the hub, in `<home>`, or via env override.
pub fn find_binary(home: &Path) -> Option<PathBuf> {
    if let Ok(p) = env::var("BACKPLANE_SEXCRANDR") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut cands = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join(exe_name()));
            cands.push(dir.join(dev_exe_name()));
        }
    }
    cands.push(home.join("sexcrandr").join(exe_name()));
    cands.push(home.join("sexcrandr").join(dev_exe_name()));
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            cands.push(dir.join(exe_name()));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

fn is_wgpu_assets(dir: &Path) -> bool {
    dir.join("shaders").join("pathtrace.wgsl").is_file()
}

fn is_valid_assets(dir: &Path) -> bool {
    is_wgpu_assets(dir) || dir.join("board.filamat").is_file()
}

/// Find the SexyRendr assets folder (`shaders/pathtrace.wgsl` for wgpu-native, or `board.filamat` for legacy Filament).
pub fn find_assets(bin: &Path, home: &Path) -> Option<PathBuf> {
    if let Ok(p) = env::var("SEXCRANDR_ASSETS_DIR") {
        let p = PathBuf::from(p);
        if is_valid_assets(&p) {
            return Some(p);
        }
    }
    let mut cands = Vec::new();
    if let Some(dir) = bin.parent() {
        cands.push(dir.join("sexcrandr-assets"));
        cands.push(dir.join("assets"));
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("sexcrandr-assets"));
            cands.push(dir.join("assets"));
        }
    }
    cands.push(home.join("sexcrandr").join("assets"));
    cands.into_iter().find(|d| is_valid_assets(d))
}

/// Find the standalone `cli.py` scene-preparation helper shipped beside the hub or in `deploy/sexcrandr`.
pub fn find_prep_cli(home: &Path) -> Option<PathBuf> {
    if let Ok(p) = env::var("BACKPLANE_SEXCRANDR_PREP") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut cands = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("sexcrandr-py").join("cli.py"));
            cands.push(dir.join("deploy").join("sexcrandr").join("cli.py"));
        }
    }
    cands.push(home.join("sexcrandr").join("py").join("cli.py"));
    cands.into_iter().find(|p| p.is_file())
}

pub fn probe(home: &Path) -> Option<Installation> {
    let bin = find_binary(home)?;
    let assets = find_assets(&bin, home)?;
    let prep_cli = find_prep_cli(home).or_else(|| bin.parent().map(|dir| dir.join("sexcrandr-py/cli.py")).filter(|cli| cli.is_file()));
    let is_wgpu = is_wgpu_assets(&assets);
    Some(Installation {
        bin,
        assets,
        prep_cli,
        is_wgpu,
    })
}

/// Find a Python interpreter (or `uv run`) capable of running scene preparation (`numpy`, `PIL`, `fitz`).
fn python_candidates(home: &Path) -> Vec<(PathBuf, Vec<String>)> {
    let mut out = Vec::new();
    if let Ok(py) = env::var("BACKPLANE_SEXCRANDR_PYTHON") {
        let p = PathBuf::from(py);
        if p.is_file() {
            out.push((p, vec![]));
        }
    }
    let venv_rel: &[&str] = if cfg!(windows) {
        &["sexcrandr-venv", "Scripts", "python.exe"]
    } else {
        &["sexcrandr-venv", "bin", "python"]
    };
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let mut p = dir.to_path_buf();
            for seg in venv_rel {
                p.push(seg);
            }
            if p.is_file() {
                out.push((p, vec![]));
            }
        }
    }
    {
        let mut p = home.join("sexcrandr");
        for seg in venv_rel {
            p.push(seg);
        }
        if p.is_file() {
            out.push((p, vec![]));
        }
    }
    if let Some(path_var) = env::var_os("PATH") {
        for name in if cfg!(windows) {
            &["python.exe", "python3.exe"][..]
        } else {
            &["python3", "python"][..]
        } {
            for dir in env::split_paths(&path_var) {
                let p = dir.join(name);
                if p.is_file() {
                    out.push((p, vec![]));
                    break;
                }
            }
        }
        let uv_name = if cfg!(windows) { "uv.exe" } else { "uv" };
        for dir in env::split_paths(&path_var) {
            let p = dir.join(uv_name);
            if p.is_file() {
                out.push((
                    p,
                    vec![
                        "run".into(),
                        "--no-project".into(),
                        "--with".into(),
                        "numpy".into(),
                        "--with".into(),
                        "pillow".into(),
                        "--with".into(),
                        "pymupdf".into(),
                        "python".into(),
                    ],
                ));
                break;
            }
        }
    }
    out
}

pub(super) async fn resolve_python(home: &Path) -> Result<(PathBuf, Vec<String>)> {
    type Candidate = (PathBuf, Vec<String>);
    static LAST: std::sync::Mutex<Option<(Vec<Candidate>, Candidate)>> = std::sync::Mutex::new(None);
    let candidates = python_candidates(home);
    if let Ok(last) = LAST.lock() {
        if let Some((previous, found)) = last.as_ref() {
            if previous == &candidates && found.0.is_file() {
                return Ok(found.clone());
            }
        }
    }
    let mut last_err = String::new();
    for (exe, prefix) in candidates.iter().cloned() {
        let mut cmd = tokio_cmd(Kind::Shell, &exe);
        cmd.args(&prefix)
            .args(["-I", "-c", "import numpy, PIL, fitz"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Ok(Ok(out)) = timeout(Duration::from_secs(30), cmd.output()).await {
            if out.status.success() {
                if let Ok(mut last) = LAST.lock() {
                    *last = Some((candidates.clone(), (exe.clone(), prefix.clone())));
                }
                return Ok((exe, prefix));
            }
            last_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        }
    }
    bail!(
        "No Python with numpy, pillow, and pymupdf found for SexyRendr scene preparation (set BACKPLANE_SEXCRANDR_PYTHON or install uv). {}",
        last_err
    )
}

/// Parse a `SEXCRANDR_STAGE:<step>/<total>:<message>` line emitted by `prepare.py`.
pub fn parse_stage_line(line: &str) -> Option<(u32, u32, String)> {
    let rest = line.trim().strip_prefix("SEXCRANDR_STAGE:")?;
    let (frac, msg) = rest.split_once(':')?;
    let (step_s, total_s) = frac.split_once('/')?;
    let step = step_s.trim().parse::<u32>().ok()?;
    let total = total_s.trim().parse::<u32>().ok()?.max(1);
    Some((step, total, msg.trim().to_string()))
}

/// Why a board was not prepared, where the preparation can tell (`SEXCRANDR_WHY:{json}`, deploy/sexcrandr/cli.py): an older KiCad than the one that saved it.
#[derive(Debug, Clone, PartialEq)]
pub struct Newer {
    pub board: String,
    pub kicad: String,
}
impl std::fmt::Display for Newer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The board was saved with KiCad {}, and KiCad {} here cannot read it", self.board, self.kicad)
    }
}
impl std::error::Error for Newer {}
impl Newer {
    /// What a window is told of a failure, to say it in its own words; null where the reason is not this one.
    pub fn said(e: &anyhow::Error) -> Value {
        e.downcast_ref::<Newer>().map_or(Value::Null, |n| serde_json::json!({"why": "newer", "board": n.board, "kicad": n.kicad}))
    }
}

pub fn parse_why_line(line: &str) -> Option<Newer> {
    let v: Value = serde_json::from_str(line.trim().strip_prefix("SEXCRANDR_WHY:")?).ok()?;
    (v["why"] == "newer").then(|| Newer { board: v["board"].as_str().unwrap_or_default().into(), kicad: v["kicad"].as_str().unwrap_or_default().into() })
}

#[path = "scene_cache.rs"]
mod scene_cache;
pub(crate) use scene_cache::current as scene_revision;

/// One preparation of a board at a time: who asks meanwhile waits and takes that one's scene from the cache.
#[derive(Default)]
struct BoardLine {
    turn: tokio::sync::Mutex<()>,
    forced: std::sync::atomic::AtomicU64,
}

fn board_line(home: &Path, pcb: &Path) -> std::sync::Arc<BoardLine> {
    use std::{collections::HashMap, sync::{Arc, LazyLock, Mutex, Weak}};
    type Lines = HashMap<(PathBuf, PathBuf), Weak<BoardLine>>;
    static LINES: LazyLock<Mutex<Lines>> = LazyLock::new(Default::default);
    let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
    lines.retain(|_, l| l.strong_count() > 0);
    let slot = lines.entry((home.into(), pcb.into())).or_default();
    slot.upgrade().unwrap_or_else(|| {
        let line = Arc::new(BoardLine::default());
        *slot = Arc::downgrade(&line);
        line
    })
}

/// How far the preparation of each board at work is, (step, of): whoever waits for one can say so.
static STAGES: std::sync::Mutex<std::collections::BTreeMap<PathBuf, (u32, u32)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The step the preparation of `pcb` is at, when one is running.
pub(crate) fn stage_of(pcb: &Path) -> Option<(u32, u32)> {
    STAGES.lock().unwrap_or_else(|e| e.into_inner()).get(pcb).copied()
}

/// Whether any board is being prepared.
pub(crate) fn preparing() -> bool { !STAGES.lock().unwrap_or_else(|e| e.into_inner()).is_empty() }

/// One board's row in `STAGES`, taken away when its preparation ends in any way.
struct AtWork<'a>(&'a Path);
impl AtWork<'_> {
    fn at(&self, step: u32, total: u32) {
        STAGES.lock().unwrap_or_else(|e| e.into_inner()).insert(self.0.into(), (step, total));
    }
}
impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        STAGES.lock().unwrap_or_else(|e| e.into_inner()).remove(self.0);
    }
}

#[cfg(test)]
pub(crate) fn at_work_for_test(pcb: &Path, meanwhile: impl FnOnce()) {
    let work = AtWork(pcb);
    work.at(3, 5);
    assert!(preparing());
    meanwhile();
}

/// Run the cached scene synthesizer (`cli.py prepare`) and return its JSON manifest summary,
/// streaming optional stage progress updates from stderr.
pub async fn prepare_scene_with_progress<F>(
    home: &Path,
    prep_cli: &Path,
    pcb: &Path,
    kicad_cli: &str,
    force: bool,
    mut on_stage: F,
) -> Result<Value>
where
    F: FnMut(u32, u32, String) + Send,
{
    let models = crate::files::kicad::blood::model_env(kicad_cli);
    let key = scene_cache::Key::new(home, prep_cli, pcb, kicad_cli, &models);
    let line = board_line(home, pcb);
    let forced = line.forced.load(std::sync::atomic::Ordering::Relaxed);
    let _turn = line.turn.lock().await;
    // one asked for again by hand that waited for another such is answered by it
    let force = force && line.forced.load(std::sync::atomic::Ordering::Relaxed) == forced;
    if let Some(summary) = key.lookup(force) {
        on_stage(4, 5, "Loaded cached PCB scene...".into());
        return Ok(summary);
    }
    let work = AtWork(pcb);
    let mut on_stage = |step, total, message| {
        work.at(step, total);
        on_stage(step, total, message);
    };
    // A save during export makes the helper discard its partial scene.
    // Retry that race even on first open, before a client has a revision.
    for attempt in 0..3 {
        let before = scene_revision(home, pcb)?;
        match prepare_once(home, prep_cli, pcb, kicad_cli, &models, force, &mut on_stage).await {
            Ok(summary) => {
                say_standins(kicad_cli, &summary);
                let mut meta = key.remember(summary);
                // Older helpers lack a model list. Also retain the pre-export
                // revision if a save raced dependency validation.
                if meta["revision"].is_null() {
                    meta["revision"] = Value::String(before);
                }
                if force {
                    line.forced.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                return Ok(meta);
            }
            Err(_) if attempt < 2 && scene_revision(home, pcb)? != before => {
                tokio::time::sleep(Duration::from_millis(180)).await;
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// The log's line for a scene with parts drawn as simple shapes: the KiCad that drew the rest, and where its models were looked for.
fn say_standins(kicad_cli: &str, summary: &Value) {
    let n = summary["standins"].as_array().map_or(0, Vec::len);
    if n > 0 {
        let (l, of) = (&summary["library"], if kicad_cli.is_empty() { "the KiCad found" } else { kicad_cli });
        eprintln!("SexyRendr: {n} parts have no 3D model, with {of}; library models not found: {}; looked in {}", l["missing"], l["looked"]);
    }
}

async fn prepare_once(
    home: &Path,
    prep_cli: &Path,
    pcb: &Path,
    kicad_cli: &str,
    models: &[(String, String)],
    force: bool,
    on_stage: &mut (impl FnMut(u32, u32, String) + Send),
) -> Result<Value> {
    let (py, prefix) = resolve_python(home).await?;
    let mut cmd = tokio_cmd(Kind::Shell, &py);
    cmd.args(&prefix)
        .arg("-I")
        .arg(prep_cli)
        .arg("prepare")
        .arg("--pcb")
        .arg(pcb);
    if !kicad_cli.is_empty() {
        cmd.arg("--kicad-cli").arg(kicad_cli);
    }
    if force {
        cmd.arg("--force");
    }
    cmd.envs(models.iter().map(|(k, v)| (k, v)));
    // The renderer does the sums of the board's pictures several times faster than NumPy, which does them where it cannot.
    if let Some(bin) = find_binary(home).filter(|bin| find_assets(bin, home).is_some_and(|dir| is_wgpu_assets(&dir))) {
        cmd.env("SEXCRANDR_PAINTER", bin);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .context("Failed to start SexyRendr scene preparation")?;
    let mut stdout_pipe = child.stdout.take().context("Missing stdout pipe")?;
    let stderr_pipe = child.stderr.take().context("Missing stderr pipe")?;

    let stdout_task = tokio::spawn(async move {
        let mut buf = String::new();
        let _ = stdout_pipe.read_to_string(&mut buf).await;
        buf
    });

    let mut stderr_lines = BufReader::new(stderr_pipe).lines();
    let (mut stderr_all, mut why) = (String::new(), None);
    let (begun, mut steps) = (std::time::Instant::now(), String::new());
    let status = timeout(Duration::from_secs(300), async {
        while let Ok(Some(line)) = stderr_lines.next_line().await {
            if let Some((step, total, msg)) = parse_stage_line(&line) {
                steps.push_str(&format!(", step {step} at {:.1} s", begun.elapsed().as_secs_f32()));
                on_stage(step, total, msg);
            } else if let Some(newer) = parse_why_line(&line) {
                why = Some(newer);
            } else {
                if !stderr_all.is_empty() {
                    stderr_all.push('\n');
                }
                stderr_all.push_str(&line);
            }
        }
        child.wait().await
    })
    .await
    .context("SexyRendr scene preparation timed out after 300s")??;

    let stdout = stdout_task.await.unwrap_or_default();
    if let Some(newer) = why.filter(|_| !status.success()) {
        return Err(newer.into());
    }
    ensure!(
        status.success(),
        "SexyRendr scene preparation failed ({}): {}",
        status,
        stderr_all.trim()
    );
    let name = pcb.file_name().unwrap_or_default().to_string_lossy();
    eprintln!("SexyRendr: {name} prepared in {:.1} s{steps}, with {kicad_cli}", begun.elapsed().as_secs_f32());
    let line = stdout
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .with_context(|| format!("SexyRendr scene prep emitted no JSON summary: {stdout}"))?;
    serde_json::from_str(line).context("Invalid JSON from SexyRendr scene preparation")
}

/// Apply the optional bottom-left Backplane watermark to a rendered PNG.
pub async fn apply_watermark(
    home: &Path,
    prep_cli: &Path,
    png: &Path,
    scene_json: &Path,
    board_name: &str,
    renderer: &str,
    shot: &str,
) -> Result<()> {
    let (py, prefix) = resolve_python(home).await?;
    let mut cmd = tokio_cmd(Kind::Shell, &py);
    cmd.args(&prefix)
        .arg("-I")
        .arg(prep_cli)
        .arg("watermark")
        .arg("--png")
        .arg(png)
        .arg("--scene")
        .arg(scene_json)
        .arg("--board")
        .arg(board_name)
        .arg("--renderer")
        .arg(renderer)
        .arg("--shot")
        .arg(shot)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let out = timeout(Duration::from_secs(30), cmd.output())
        .await
        .context("SexyRendr watermark timed out")??;
    ensure!(
        out.status.success(),
        "SexyRendr watermark failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(())
}
