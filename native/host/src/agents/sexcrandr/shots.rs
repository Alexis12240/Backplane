//! `sexcrandr_shots`: a script of camera moves over the board, and of the board being built, in a large window that plays it live
//! while it is saved as a film. What the script says is the renderer's (`native/sexcrandr_wgpu/src/Shots.h`), and so are its errors.
use super::*;
use tokio::process::{ChildStdout, Command};

/// How long the tool waits for the end before it answers that the film is on its way.
const PATIENCE: Duration = Duration::from_secs(45);
/// Until the window has the board and has read the script.
const BEGIN: Duration = Duration::from_secs(120);

pub(super) fn tool() -> Value {
    let size = json!({"type":"integer","minimum":128,"maximum":3840});
    json!({
        "name": "sexcrandr_shots",
        "description": "Direct SexyRendr: play camera shots over the board in a large window, live, while they are saved as an MP4 without any editing. A shot moves the camera through poses and can build the board (copper, mask, silkscreen, solder, then the parts coming down into place). Drawn in real time, not path traced. Use it when the person asks for a shot, a fly-over, a close-up, a turn or an assembly animation. It is an animation of the real design, not a manufacturing process.",
        "annotations": {"readOnlyHint": false},
        "inputSchema": {
            "type": "object",
            "properties": {
                "shots": {
                    "type": "array", "minItems": 1, "maxItems": 40,
                    "description": "In order, 180 seconds at most together. A shot with one pose moves there from where the last one ended; one with several is cut to and goes its own way.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": {"type": "string"},
                            "seconds": {"type": "number", "minimum": 0.1, "maximum": 120, "description": "Of movement (default 5)."},
                            "hold": {"type": "number", "minimum": 0, "maximum": 30, "description": "Seconds it stands still after it (default 0)."},
                            "ease": {"type": "boolean", "description": "Starts and stops softly (default true)."},
                            "side": {"type": "string", "enum": ["front", "back"], "description": "The side of the board that is up."},
                            "build": {"type": "array", "items": {"type": "string", "enum": ["copper", "mask", "silkscreen", "solder", "parts"]}, "description": "What comes onto the board during this shot. Until then it is not there."},
                            "apart": {"type": "boolean", "description": "With build parts: they hang above the board from the start of the shot, an exploded view that comes together."},
                            "path": {
                                "type": "array", "maxItems": 24,
                                "description": "Poses, evenly spread over the seconds. What one leaves out is as in the pose before.",
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "look": {"description": "What is in the middle: \"board\", a part's reference, or [x, y] in the board's millimetres."},
                                        "width": {"type": "number", "minimum": 1, "maximum": 2000, "description": "Millimetres seen across the picture there: small is near. Default: what is looked at, with room around it."},
                                        "yaw": {"type": "number", "description": "Degrees around the board, 0 from its bottom edge. 0 to 360 is once around."},
                                        "pitch": {"type": "number", "minimum": -89, "maximum": 89, "description": "Degrees above the board: 89 straight down, 8 skims the copper."},
                                        "roll": {"type": "number"},
                                        "height": {"type": "number", "minimum": -5, "maximum": 200, "description": "Millimetres above the board of the point looked at."}
                                    },
                                    "additionalProperties": false
                                }
                            }
                        },
                        "additionalProperties": false
                    }
                },
                "pcb": {"type": "string", "description": "Optional path to a .kicad_pcb. Defaults to the project's PCB."},
                "save": {"type": "boolean", "description": "Save the film (default true). False only plays it."},
                "out": {"type": "string", "description": "MP4 path under the project (default renders/<board>_shots.mp4)."},
                "window": {"type": "boolean", "description": "Open the window (default true). False saves without one."},
                "width": size, "height": size,
                "studio": {"type": "string", "enum": STUDIOS},
                "hdri": {"type": "string", "enum": HDRIS},
                "mat": {"type": "boolean"}
            },
            "required": ["shots"],
            "additionalProperties": false
        }
    })
}

/// What the renderer says of a film on its way.
#[derive(Debug, PartialEq)]
enum Said { Began(f32), At(u32), Done, Stopped, Failed(String) }

fn said(line: &str) -> Option<Said> {
    let rest = line.strip_prefix("play ")?;
    Some(match rest.split_once(' ').unwrap_or((rest, "")) {
        ("began", s) => Said::Began(s.parse().ok()?),
        ("ok", _) => Said::Done,
        ("stopped", _) => Said::Stopped,
        ("failed", why) => Said::Failed(why.into()),
        (n, _) => Said::At(n.parse().ok()?),
    })
}

/// Drops the script with the window that read it.
struct Script(PathBuf);
impl Drop for Script {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

struct Ask { save: Option<PathBuf>, window: bool, width: i64, height: i64 }

fn ask(root: &Path, pcb: &Path, args: &Value) -> Result<Ask> {
    ensure!(args["shots"].as_array().is_some_and(|s| !s.is_empty()), "shots must be a list of at least one shot");
    let window = args["window"].as_bool().unwrap_or(true);
    let save = args["save"].as_bool().unwrap_or(true);
    ensure!(window || save, "Without a window the film has to be saved");
    let save = if save {
        let stem = pcb.file_stem().and_then(|s| s.to_str()).unwrap_or("board");
        let default = format!("renders/{stem}_shots.mp4");
        let out = args["out"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&default);
        ensure!(out.to_ascii_lowercase().ends_with(".mp4"), "out path must end with .mp4");
        Some(safe_rel_path(root, out)?)
    } else { None };
    Ok(Ask { save, window, width: args["width"].as_i64().unwrap_or(1920), height: args["height"].as_i64().unwrap_or(1080) })
}

fn command(inst: &runtime::Installation, scene: &Path, script: &Path, a: &Ask, args: &Value) -> Command {
    let mut cmd = tokio_cmd(Kind::Local, &inst.bin);
    cmd.env("SEXCRANDR_ASSETS_DIR", &inst.assets)
        .arg("--scene").arg(scene)
        .arg("--play").arg(script)
        .arg("--studio").arg(args["studio"].as_str().unwrap_or("dark"))
        .arg("--width").arg(a.width.to_string())
        .arg("--height").arg(a.height.to_string());
    if let Some(file) = &a.save { cmd.arg("--save").arg(file); }
    cmd.arg(if a.window { "--fullscreen" } else { "--headless" });
    if let Some(hdri) = args["hdri"].as_str().filter(|h| !h.is_empty()) { cmd.arg("--hdri").arg(hdri); }
    if args["mat"] == false { cmd.arg("--no-mat"); }
    if let Some(parent) = scene.parent() { cmd.current_dir(parent); }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    cmd
}

/// The next thing it says; None when it has ended.
async fn next(lines: &mut tokio::io::Lines<BufReader<ChildStdout>>) -> Option<Said> {
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(s) = said(&line) { return Some(s) }
    }
    None
}

pub(super) async fn play(home: &Path, root: &Path, pcb: &Path, inst: &runtime::Installation, scene: &Path, args: &Value) -> Result<Value> {
    ensure!(inst.is_wgpu, "This SexyRendr is too old to play shots");
    let a = ask(root, pcb, args)?;
    if let Some(dir) = a.save.as_deref().and_then(Path::parent) { fs::create_dir_all(dir)? }
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = home.join("cache/sexcrandr");
    fs::create_dir_all(&dir)?;
    let script = Script(dir.join(format!("play-{}-{}.json", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))));
    fs::write(&script.0, json!({"shots": args["shots"]}).to_string())?;

    let mut cmd = command(inst, scene, &script.0, &a, args);
    crate::plat::proc::own_group_tokio(&mut cmd);
    let mut child = cmd.spawn().with_context(|| format!("Could not start SexyRendr at {}", inst.bin.display()))?;
    let pid = child.id().context("Missing Studio PID")?;
    crate::plat::proc::adopt(pid, false);
    let mut lines = BufReader::new(child.stdout.take().context("Missing renderer stdout")?).lines();

    let seconds = match timeout(BEGIN, next(&mut lines)).await {
        Ok(Some(Said::Began(s))) => s,
        end => {
            // It stays open on the board when only the script was wrong, and that is no use to anyone.
            let _ = child.start_kill();
            let _ = child.wait().await;
            match end {
                Ok(Some(Said::Failed(why))) => bail!("SexyRendr cannot play this: {why}"),
                Err(_) => bail!("SexyRendr did not start within {} s", BEGIN.as_secs()),
                _ => bail!("SexyRendr closed before it could play. Is there a screen on this machine? `window: false` saves the film without one."),
            }
        }
    };
    let mut share = 0;
    let end = timeout(PATIENCE, async {
        loop {
            match next(&mut lines).await {
                Some(Said::At(n)) => share = n,
                Some(Said::Began(_)) => (),
                other => return other,
            }
        }
    }).await;
    // The window stays the person's: it is read to its end, or it would stop at a full pipe.
    tokio::spawn(async move {
        let _script = script;
        while next(&mut lines).await.is_some() {}
        let _ = child.wait().await;
    });
    let state = match end {
        Ok(Some(Said::Done)) => "done",
        Ok(Some(Said::Failed(why))) => bail!("The film could not be saved: {why}"),
        Ok(_) => "stopped",
        Err(_) => if a.save.is_some() { "saving" } else { "playing" },
    };
    let file = a.save.as_ref().filter(|_| state != "stopped");
    Ok(json!({
        "state": state, "seconds": seconds, "pid": pid,
        "film": file.map(|f| f.display().to_string()),
        "percent": if state == "done" { 100 } else { share },
        "note": match state {
            "saving" => "It is still being drawn. The file appears under its name when it is whole.",
            "stopped" => "The person closed it before the end, and nothing was saved.",
            _ => "Space plays it again in the window, Escape closes it.",
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_renderer_says_is_understood() {
        assert_eq!(said("play began 7.5"), Some(Said::Began(7.5)));
        assert_eq!(said("play 40"), Some(Said::At(40)));
        assert_eq!(said("play ok"), Some(Said::Done));
        assert_eq!(said("play failed shot 1: no such key `zoom`"), Some(Said::Failed("shot 1: no such key `zoom`".into())));
        assert_eq!(said("status 4 spp"), None);
    }

    #[test]
    fn a_film_stays_in_the_project_and_needs_a_window_or_a_file() {
        let tmp = crate::plat::tmp::dir("sexcrandr-play");
        let pcb = tmp.path().join("amp.kicad_pcb");
        let of = |v: Value| ask(tmp.path(), &pcb, &v);
        let one = json!([{"path": [{"look": "board"}]}]);
        assert!(of(json!({"shots": one})).unwrap().save.unwrap().ends_with("renders/amp_shots.mp4"));
        assert!(of(json!({"shots": one, "save": false})).unwrap().save.is_none());
        for bad in [json!({}), json!({"shots": []}), json!({"shots": one, "out": "../x.mp4"}), json!({"shots": one, "out": "x.avi"}),
            json!({"shots": one, "save": false, "window": false})] {
            assert!(of(bad.clone()).is_err(), "{bad}");
        }
    }
}
