//! PCB studio for the 3D and Split pages. The interactive process belongs to
//! this window, never the hub. A remote connection only asks for a capture.
use super::{
    heatfilm::Film,
    kicad_pane, native_child as nc,
    solid::{FilmBar, FilmOn, RendererMode, SolidPage},
};
use crate::{
    Backplane,
    hub::Command,
    i18n::{t, tf, trs},
    screens::{attach, ctxmenu, images, media_copy, mgmt_live::Live, netmap::Map},
    theme,
};
use gpui::{prelude::*, *};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::Stdio,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

#[cfg(any(windows, target_os = "macos", test))]
mod picture;
#[cfg(any(windows, target_os = "macos", test))]
mod dials;
#[cfg(any(windows, target_os = "macos"))]
mod stream;
#[cfg(any(windows, target_os = "macos"))]
mod swap;

mod movie;
mod proc;

pub(crate) const BRAND: &str = "SexyRendr"; // i18n-ok: product name
const PNG_OK: &str = "png ok"; // i18n-ok: renderer reply
const PNG: &str = "PNG"; // i18n-ok: file format
const SHOTS: &[&str] = &[
    "hero", "top", "bottom", "front", "right", "back", "left", "closeup", "edge", "corner",
];
/// How long a renderer nobody looks at is kept. It draws nothing then, and holds its memory.
const PARKED: Duration = Duration::from_secs(600);
/// How long a board is on show in 2D before its 3D is made ready.
const AHEAD: Duration = Duration::from_millis(1500);
/// How long the renderer's first picture takes to fade in over the light page's.
#[cfg(any(windows, target_os = "macos", test))]
const FADE: Duration = Duration::from_millis(700);
/// How often the renderer follows the light page's view before its first picture.
const AIMS: u8 = 6;
/// The hub's five steps for a scene, and the renderer's own of taking it in.
const STEPS: u64 = 6;
static NEXT: AtomicU64 = AtomicU64::new(0x5352_0000_0000_0000);

// Use shared capture labels when present, including camera presets unique to the studio.
fn capture_label(name: &str, fallback: &str) -> String {
    crate::i18n::catalog()
        .message_in(
            &format!("sexcrandr.phone.{name}"),
            crate::i18n::active_lang(),
            &[],
        )
        .unwrap_or_else(|| fallback.to_owned())
}

fn shot_label(shot: &str) -> String {
    match shot {
        "hero" => t("viewer.c.view.iso"),
        "top" | "bottom" | "front" | "back" | "left" | "right" => {
            t(&format!("viewer.c.view.{shot}"))
        }
        _ => t(&format!("sexcrandr.shot.{shot}")),
    }
}

/// The home of the hub on this machine, for a hub that does not say its own with the scene.
fn hub_home() -> Option<PathBuf> {
    let saved = crate::hubs::local_target(&crate::hubs::load());
    saved.and_then(|(_, token)| crate::launch::home_of_token(&token))
}

/// The program and its assets, looked for as the hub does (bp_plat::sexcrandr).
fn program(home: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    let bin = bp_plat::sexcrandr::find_binary(home)?;
    let assets = bp_plat::sexcrandr::find_assets(&bin, home).filter(|dir| bp_plat::sexcrandr::is_wgpu_assets(dir))?;
    Some((bin, assets))
}

/// What the way to the first picture took, a line a step with the time of day in UTC, in the file `BACKPLANE_STUDIO_TIMES` names
/// (a window started from Windows' desktop has no other place to say it).
fn times(what: &str) {
    let Some(path) = std::env::var_os("BACKPLANE_STUDIO_TIMES") else { return }; // i18n-ok: process environment
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (s, ms) = (now.as_secs() % 86400, now.subsec_millis());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{:02}:{:02}:{:02}.{ms:03} {what}", s / 3600, s / 60 % 60, s % 60); // i18n-ok: log
    }
}

/// The pictures of a view in motion as the window took them, and as it drew them.
#[cfg(any(windows, target_os = "macos"))]
#[derive(Default)]
struct Shown {
    taken: u32,
    drawn: std::cell::Cell<u32>,
    fresh: std::cell::Cell<bool>,
    last: Option<Instant>,
    gap: Duration,
}
#[cfg(any(windows, target_os = "macos"))]
impl Shown {
    fn add(&mut self, now: Instant) {
        self.gap = self.last.replace(now).map_or(self.gap, |last| self.gap.max(now - last));
        self.taken += 1;
        self.fresh.set(true);
    }
    fn draw(&self) {
        self.drawn.set(self.drawn.get() + u32::from(self.fresh.replace(false)));
    }
}
#[cfg(any(windows, target_os = "macos"))]
impl std::fmt::Display for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        // the wait for the picture at rest, some 200 ms after the last move, is one of them
        write!(f, "the window took {} and drew {}, longest wait {} ms", self.taken, self.drawn.get(), self.gap.as_millis()) // i18n-ok: log
    }
}

type FileStamp = (PathBuf, bp_plat::plat::FileStamp);

fn unchanged(files: &[FileStamp]) -> bool {
    !files.is_empty()
        && files
            .iter()
            .all(|(path, expected)| bp_plat::plat::file_stamp(path).ok() == Some(*expected))
}

// Keep the two image actions visible together. Reserve space for More even
// when a split pane can only show those three buttons.
fn camera_count(labels: &[usize], width: f32, scale: f32) -> usize {
    let mut room = width - 16. - 3. * (16. * scale + 14.);
    labels
        .iter()
        .take_while(|&&chars| {
            room -= 24. + chars as f32 * 12. * scale;
            room >= 0.
        })
        .count()
}

fn copy_render(image: &Image, write: impl FnOnce(&Image) -> bool) -> bool {
    image.format == ImageFormat::Png
        && image.bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && write(image)
}

// The renderer writes a single PNG here. Never accept paths from stdout.
struct ClipboardDir(PathBuf);

/// Where a saved picture or film goes.
fn snap_dir() -> Option<PathBuf> {
    std::env::var_os("BACKPLANE_GPUI_SNAP_DIR") // i18n-ok: process environment
        .map(PathBuf::from)
        .or_else(|| crate::plat::user_home().map(|h| h.join("Pictures/Backplane"))) // i18n-ok: original viewer directory
}

fn save_snapshot(png: &[u8]) -> std::io::Result<String> {
    let dir = snap_dir().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let name = format!("studio-{stamp}.png");
    let path = dir.join(&name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(error) = file.write_all(png) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(name)
}

impl ClipboardDir {
    fn create() -> Option<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).ok()?;
        let base = crate::plat::backplane_cache_dir()?;
        std::fs::create_dir_all(&base).ok()?;
        let dir = base.join(format!("studio-{:032x}", u128::from_le_bytes(bytes)));
        let builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            let mut builder = builder;
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
        };
        builder.create(&dir).ok()?;
        Some(Self(dir))
    }
}
impl Drop for ClipboardDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0); // this window's own, made above
    }
}

struct ChildPane {
    #[cfg(any(windows, target_os = "macos"))]
    stream: stream::Stream,
    /// The heat film it shows, or the map of a net or a case, how many it was given, and the private folder they are written to.
    film: Option<Arc<Film>>,
    /// The picture of the circuit a hand works (mgmt_live.rs).
    live: Option<Arc<str>>,
    map: Option<Rc<Map>>,
    given_n: u32,
    private: Option<PathBuf>,
    /// The film being saved (movie.rs).
    movie: Option<movie::Movie>,
    notice: Option<(Instant, String)>,
    status: String,
    bindings: String,
    dependencies: Arc<Vec<FileStamp>>,
    child: proc::Proc,
    commands: std::sync::mpsc::Sender<String>,
    ortho: bool,
    inspector: bool,
    view: String,
    generation: u64,
    scene: PathBuf,
    modified: bp_plat::plat::FileStamp,
    /// Started ahead of its scene, which it has not been given yet.
    waiting: bool,
    embedded: bool,
    /// The board its scene is of: kept warm over a change of board, it is not shown for another.
    board: String,
    /// It has drawn a picture of that board. Its window is there long before, while shaders and the scene load.
    drawn: bool,
    /// It says when it has (`present`, `loaded`): one from before those words is started anew for another board.
    says: bool,
    /// Since when its first picture of the board is waited for.
    waits: Instant,
    started: Instant,
    /// Movements in a row it was slow in (`gpuuse::Pace`), and when its view last moved.
    #[cfg(any(windows, target_os = "macos"))]
    slow: u32,
    #[cfg(any(windows, target_os = "macos"))]
    moved: Instant,
    /// Whether a quick and a finished picture of this scene have come.
    #[cfg(any(windows, target_os = "macos"))]
    pictured: [bool; 2],
    #[cfg(any(windows, target_os = "macos"))]
    shown: Shown,
    top: u64,
    container: u64,
    frame: Option<u64>,
    /// When its window was taken into the pane, and whether it has said a word by then or since (set where its output is read).
    adopted: Option<Instant>,
    heard: Arc<AtomicBool>,
    marker: Arc<Mutex<Option<HitboxId>>>,
    /// Where its own window lies.
    place: Arc<Mutex<Option<Bounds<Pixels>>>>,
    /// For each part asked for and not answered yet, where a menu is to open with it.
    asked: std::collections::VecDeque<Option<Point<Pixels>>>,
    /// The background it was told last.
    back: String,
    placed: Option<(nc::R, Vec<nc::R>)>,
    root: (i32, i32),
    /// The part it was last told to light.
    lit: String,
    /// It has no picture of this board yet, so it may still be told where the light page's view stands.
    aiming: bool,
    /// The view it was last told, and how often: a view that never rests is not followed for ever.
    look: (Option<[f32; 7]>, u8),
    /// When its first picture of this board came.
    #[cfg(any(windows, target_os = "macos"))]
    arrived: Option<Instant>,
    /// It has a first picture that was not on the screen yet.
    #[cfg(any(windows, target_os = "macos"))]
    fresh: bool,
}
impl Drop for ChildPane {
    fn drop(&mut self) {
        self.child.end();
        if self.container != 0 {
            nc::note_pane_on_screen(self.top, self.container, false);
            nc::discard_events_for(self.container);
            nc::destroy(self.container);
        }
    }
}

impl ChildPane {
    #[cfg(any(windows, target_os = "macos"))]
    fn hurry(&self) {
        self.child.hurry();
    }
    fn ready(&self) -> bool {
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.drawn && self.stream.image.is_some()
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            self.frame.is_some() && self.drawn
        }
    }
    /// Without a scene it makes its shaders ready and waits for `show`. `home`: the hub's.
    fn start(scene: Option<&Path>, home: Option<&Path>, cx: &mut Context<Backplane>) -> Option<Self> {
        Self::start_on(scene, home, super::gpuuse::studio_card(), false, cx)
    }
    /// `card`: the one it is to draw on (gpuuse.rs). `quiet`: it works behind the one on show, and gives way to it.
    fn start_on(scene: Option<&Path>, home: Option<&Path>, card: &str, quiet: bool, cx: &mut Context<Backplane>) -> Option<Self> {
        let (bin, assets) = program(home)?;
        if scene.is_some_and(|s| !s.is_absolute() || !s.is_file()) {
            return None;
        }
        let mut cmd = bp_plat::proc::std_cmd(bp_plat::proc::Kind::Local, &bin);
        cmd.env("BACKPLANE_SEXCRANDR_EMBED", "1") // i18n-ok: child process environment
            .env("SEXCRANDR_ASSETS_DIR", assets) // i18n-ok: child process environment
            .env(
                "BACKPLANE_STUDIO_LABELS", // i18n-ok: child environment variable
                json!({
                    "realtime": t("sexcrandr.realtime"), "trace":t("sexcrandr.trace"),
                    "mat":t("sexcrandr.mat"), "dof":t("sexcrandr.dof"),
                    "studio":t("sexcrandr.studio"), "exposure":t("sexcrandr.exposure"), "aperture":t("sexcrandr.aperture"),
                    "light":t("settings.theme.light"),"dark":t("settings.theme.dark")
                })
                .to_string(),
            )
            .env("BACKPLANE_SEXCRANDR_GPU", card) // i18n-ok: child process environment
            .args(["--width", "960", "--height", "640"])
            .current_dir(scene.map_or(bin.as_path(), |s| s).parent()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        match scene {
            Some(scene) => cmd.arg("--scene").arg(scene),
            None => cmd.arg("--wait"),
        };
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            cmd.env("SDL_VIDEODRIVER", "x11"); // i18n-ok: SDL environment
            // X11 can reparent a surviving child back to the root after a crash.
            // Only async-signal-safe system calls are made between fork and exec.
            let parent = std::process::id();
            unsafe {
                cmd.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::getppid() as u32 != parent {
                        libc::_exit(1);
                    }
                    Ok(())
                });
            }
        }
        #[cfg(windows)]
        cmd.envs(super::solid_gpu::HIDING_LAYERS_OFF);
        let clipboard = ClipboardDir::create();
        let private = clipboard.as_ref().map(|d| d.0.clone());
        if let Some(dir) = &clipboard {
            cmd.env("BACKPLANE_STUDIO_COPY", dir.0.join("copy.png")); // i18n-ok: child environment
        } else {
            cmd.env_remove("BACKPLANE_STUDIO_COPY"); // i18n-ok: child environment
        }
        #[cfg(any(windows, target_os = "macos"))]
        let stream = {
            cmd.arg("--serve");
            // pictures without JPEG: faster over a Windows pipe; over a Mac's pipe a full-size one takes longer than the JPEG work it saves
            if cfg!(windows) {
                cmd.arg("--raw");
            }
            stream::Stream {
                png: clipboard.as_ref().map(|d| d.0.join("copy.png")),
                dof: true,
                mat: true,
                aperture: 180,
                ..Default::default()
            }
        };
        #[cfg(any(windows, target_os = "macos"))]
        let export = stream.export.clone();
        let started = Instant::now();
        // A blocking save dialog or GPU upload must never stall the desktop.
        let (commands, rx) = std::sync::mpsc::channel::<String>();
        let (sender, events) =
            async_channel::bounded(if cfg!(any(windows, target_os = "macos")) { 2 } else { 32 });
        let heard = Arc::new(AtomicBool::new(false));
        let hears = heard.clone();
        let what = if scene.is_some() { "renderer started with a scene" } else { "renderer started, waiting for a scene" }; // i18n-ok: log
        let child = proc::Proc::start(cmd, quiet, rx, move || times(what), move |output| {
            let mut reader = BufReader::new(output);
            while let Some(mut line) = (&mut reader).lines().next().and_then(Result::ok) {
                hears.store(true, Ordering::Relaxed);
                #[cfg(any(windows, target_os = "macos"))]
                if picture::header(&line) {
                    let Some(data) = picture::read(&line, &mut reader) else {
                        break;
                    };
                    if sender.send_blocking((line, Some(data))).is_err() {
                        break;
                    }
                    continue;
                }
                let bytes = if matches!(line.as_str(), "copied" | "snapshot" | PNG_OK) {
                    clipboard.as_ref().and_then(|dir| {
                        let path = dir.0.join("copy.png");
                        let data = std::fs::read(&path).ok();
                        let _ = std::fs::remove_file(path);
                        data
                    })
                } else {
                    None
                };
                #[cfg(any(windows, target_os = "macos"))]
                if line.starts_with("png ") {
                    let action = export.swap(0, Ordering::Relaxed);
                    line = match (line.as_str(), action) {
                        (PNG_OK, stream::SAVE) => "snapshot",
                        (PNG_OK, stream::COPY) => "copied",
                        _ => "failed",
                    }
                    .into();
                }
                if line == "snapshot" {
                    line = bytes
                        .as_deref()
                        .and_then(|png| save_snapshot(png).ok())
                        .map(|name| format!("saved:{name}"))
                        .unwrap_or_else(|| "failed".into());
                }
                if sender.send_blocking((line, bytes)).is_err() {
                    break;
                }
            }
        });
        cx.spawn(async move |weak, cx| {
            #[cfg(any(windows, target_os = "macos"))]
            let mut last_frame = None;
            #[cfg(any(windows, target_os = "macos"))]
            let mut held = None;
            loop {
                #[cfg(any(windows, target_os = "macos"))]
                let said = held.take();
                #[cfg(not(any(windows, target_os = "macos")))]
                let said = None;
                let said = match said {
                    Some(said) => said,
                    None => match events.recv().await {
                        Ok(said) => said,
                        Err(_) => break,
                    },
                };
                #[cfg(any(windows, target_os = "macos"))]
                let said = picture::newest(said, || events.try_recv().ok(), &mut held);
                let (event, bytes) = said;
                #[cfg(any(windows, target_os = "macos"))]
                let (event, bytes, picture) = if picture::header(&event) {
                    let Some(bytes) = bytes else { continue };
                    let line = event.clone();
                    let picture = cx
                        .background_executor()
                        .spawn(async move { picture::decode(&line, bytes) })
                        .await;
                    (event, None, picture)
                } else {
                    (event, bytes, None)
                };
                if !weak
                    .update(cx, |app, cx| {
                        #[cfg(any(windows, target_os = "macos"))]
                        if app.screens.studio.next.as_ref().is_some_and(|n| n.is(started)) {
                            if let Some(image) = picture.clone()
                                && let Some(old) = last_frame.replace(image)
                            {
                                cx.drop_image(old, None);
                            }
                            app.studio_next_says(&event, picture, cx);
                            return true;
                        }
                        #[cfg(any(windows, target_os = "macos"))]
                        if app.screens.studio.child.as_ref().is_some_and(|p| p.started == started) {
                            if let Some(pace) = super::gpuuse::pace(&event) {
                                app.studio_pace(pace);
                            }
                            if event.starts_with("look ") {
                                app.studio_stands(&event);
                                return true;
                            }
                        }
                        #[cfg(any(windows, target_os = "macos"))]
                        let look = app.screens.studio.page.as_ref().and_then(|s| s.read(cx).studio_look());
                        let Some(p) = app
                            .screens
                            .studio
                            .child
                            .as_mut()
                            .filter(|p| p.started == started)
                        else {
                            return false;
                        };
                        #[cfg(any(windows, target_os = "macos"))]
                        {
                            // the next pictures are of the scene it was given last
                            p.drawn |= event == "loaded";
                            if picture.is_some() && !p.drawn {
                                return true;
                            }
                            if picture.is_some() && p.aiming {
                                if p.aim(look) {
                                    return true;
                                }
                                p.aiming = false;
                                p.fresh = true;
                            }
                            if let Some(image) = picture {
                                if !p.drawn {
                                    return true;
                                }
                                p.stream.image = Some(image.clone());
                                if let Some(old) = last_frame.replace(image) {
                                    cx.drop_image(old, None);
                                }
                                let fields: Vec<_> = event.split_whitespace().collect();
                                if let [_, _, _, _, samples, ortho, view] = fields.as_slice() {
                                    p.ortho = *ortho == "1";
                                    p.view = view.to_string();
                                    let traced = usize::from(*samples != "0");
                                    if traced == 0 {
                                        p.moved = Instant::now();
                                        p.shown.add(Instant::now());
                                    }
                                    if !std::mem::replace(&mut p.pictured[traced], true) {
                                        times(["first picture", "first finished picture"][traced]); // i18n-ok: log
                                    }
                                    p.status = if *samples == "0" {
                                        t("sexcrandr.realtime")
                                    } else {
                                        String::new()
                                    };
                                    if std::env::var_os("BACKPLANE_STUDIO_TIMING").is_some() {
                                        eprintln!("GPUI Studio {event}");
                                    }
                                }
                                cx.notify();
                                return true;
                            }
                        }
                        if event.starts_with("pace ") {
                            #[cfg(any(windows, target_os = "macos"))]
                            let event = format!("{event}; {}", std::mem::take(&mut p.shown)); // i18n-ok: log
                            times(&event);
                            return true;
                        }
                        if event.starts_with("woke ") {
                            times(&event);
                            return true;
                        }
                        if super::gpuuse::studio_says(&event) {
                            times(&format!("{event}; the 3D renderer setting is {}", RendererMode::current().name())); // i18n-ok: log
                            let _ = super::gpuuse::cards(); // looked for from here, away from this thread
                            cx.background_executor()
                                .spawn(async {
                                    Timer::after(Duration::from_secs(5)).await;
                                    times(&super::gpuuse::cards());
                                })
                                .detach();
                            return true;
                        }
                        if let Some(rays) = event.strip_prefix("rays ") {
                            times(match rays { "on" => "ray tracing cores: in use", "off" => "ray tracing cores: not in use", _ => "ray tracing cores: this build has no use of them" }); // i18n-ok: log
                            return true;
                        }
                        // the pane's own window: its next answer is what was right-clicked there
                        if let Some(at) = event.strip_prefix("menu ") {
                            let mut at = at.split(' ').filter_map(|v| v.parse::<f32>().ok());
                            if let (Some(x), Some(y), Some(b)) = (at.next(), at.next(), *p.place.lock().unwrap()) {
                                let at = point(b.origin.x + b.size.width * x, b.origin.y + b.size.height * y);
                                p.asked.push_back(Some(at));
                            }
                            return true;
                        }
                        if let Some(part) = event.strip_prefix("picked") {
                            let menu = p.asked.pop_front().flatten();
                            // the board under the pointer says nothing about the part that was chosen
                            if menu.is_none() || !part.trim().is_empty() {
                                crate::screens::plotview::probe_part(app, part.trim());
                            }
                            if let Some(at) = menu {
                                app.studio_menu(at, part.trim(), cx);
                            }
                            cx.notify();
                            return true;
                        }
                        if crate::screens::mgmt_live::of_hand(&event) {
                            crate::screens::mgmt_live::event(app, &event, cx);
                            #[cfg(any(windows, target_os = "macos"))]
                            if app.screens.studio.child.as_mut().is_some_and(|p| p.stream.took(&event)) {
                                crate::screens::mgmt_live::event(app, "up", cx);
                            }
                            return true;
                        }
                        if event == "refresh" {
                            app.studio_action("refresh", cx);
                            return true;
                        }
                        if event == "escape" && !app.screens.studio.more && p.inspector {
                            let _ = p.commands.send("inspector\n".into());
                        }
                        if event == "dismiss" || event == "escape" {
                            app.screens.studio.more = false;
                            cx.notify();
                            return true;
                        }
                        if let Some(status) = event.strip_prefix("status ") {
                            p.status = if status == "rt" {
                                t("sexcrandr.realtime")
                            } else {
                                status.to_string()
                            };
                        }
                        let mut event = event;
                        if let Some(said) = movie::said(&event) {
                            event = match (said, p.movie.take()) {
                                (movie::Said::At(done, all), Some(mut movie)) => {
                                    movie.at(done, all);
                                    p.movie = Some(movie);
                                    cx.notify();
                                    return true;
                                }
                                (movie::Said::Whole, Some(movie)) => format!("saved:{}", movie.keep()), // i18n-ok: internal
                                (movie::Said::Failed(why), _) => {
                                    eprintln!("backplane-gpui: the film failed: {why}"); // i18n-ok: log
                                    format!("filmless:{why}") // i18n-ok: internal
                                }
                                _ => String::new(),
                            };
                        }
                        if event.starts_with("saved:")
                            || event.starts_with("filmless:")
                            || matches!(event.as_str(), "copied" | "failed" | "busy")
                        {
                            let message = match (event.as_str(), bytes) {
                                ("copied", Some(bytes)) => {
                                    let image = Image::from_bytes(ImageFormat::Png, bytes);
                                    if copy_render(&image, |img| cx.try_write_image(img)) {
                                        t("sexcrandr.copied")
                                    } else {
                                        t("gpui.f.note.notcopied")
                                    }
                                }
                                (name, _) if name.starts_with("saved:") => {
                                    format!("{} {}", t("sexcrandr.saved"), &name[6..])
                                }
                                ("filmless:ffmpeg", _) => t("sexcrandr.movie.ffmpeg"),
                                ("busy", _) => format!("{PNG} …"), // i18n-ok: file format and ellipsis
                                _ => t("notify.failed"),
                            };
                            let now = Instant::now();
                            p.notice = Some((now, message));
                            let duration = if event == "copied" {
                                Duration::from_millis(700)
                            } else {
                                Duration::from_secs(4)
                            };
                            cx.spawn(async move |weak, cx| {
                                Timer::after(duration).await;
                                let _ = weak.update(cx, |app, cx| {
                                    if let Some(p) = app.screens.studio.child.as_mut() {
                                        if p.notice.as_ref().is_some_and(|(at, _)| *at == now) {
                                            p.notice = None;
                                            cx.notify();
                                        }
                                    }
                                });
                            })
                            .detach();
                        }
                        if let Some(state) = event.strip_prefix("state ") {
                            if let [ortho, inspector, view] =
                                state.split_whitespace().collect::<Vec<_>>().as_slice()
                            {
                                p.ortho = *ortho == "1";
                                p.inspector = *inspector == "1";
                                p.view = (*view).into();
                            }
                        }
                        p.embedded |= event == "window";
                        // `present` comes with the first picture of a scene, the other two with any
                        #[cfg(not(any(windows, target_os = "macos")))]
                        if event == "present" {
                            (p.drawn, p.says) = (true, true);
                        } else if !p.says && (event.starts_with("status ") || event.starts_with("state ")) {
                            p.drawn = true;
                        }
                        if event == "window" || p.frame.is_none() {
                            p.tick();
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
            // GPUI's atlas outlives the pane. Release the final uploaded texture
            // even when the pane was closed before the renderer pipe drained.
            #[cfg(any(windows, target_os = "macos"))]
            if let Some(image) = last_frame {
                let _ = cx.update(|app| app.drop_image(image, None));
            }
        })
        .detach();
        Some(Self {
            #[cfg(any(windows, target_os = "macos"))]
            stream,
            film: None,
            live: None,
            map: None,
            given_n: 0,
            private,
            movie: None,
            notice: None,
            status: String::new(),
            bindings: String::new(),
            child,
            commands,
            started,
            #[cfg(any(windows, target_os = "macos"))]
            slow: 0,
            #[cfg(any(windows, target_os = "macos"))]
            moved: started,
            #[cfg(any(windows, target_os = "macos"))]
            pictured: [false; 2],
            #[cfg(any(windows, target_os = "macos"))]
            shown: Shown::default(),
            ortho: false,
            inspector: false,
            view: String::new(),
            generation: 0,
            dependencies: Default::default(),
            scene: scene.map(Path::to_owned).unwrap_or_default(),
            modified: scene.and_then(|s| bp_plat::plat::file_stamp(s).ok().flatten()),
            waiting: scene.is_none(),
            embedded: cfg!(any(windows, target_os = "macos")),
            board: String::new(),
            drawn: cfg!(any(windows, target_os = "macos")) && scene.is_some(),
            // one that can wait for its scene is from after those words
            says: cfg!(any(windows, target_os = "macos")) || scene.is_none(),
            waits: started,
            top: 0,
            container: 0,
            frame: None,
            adopted: None,
            heard,
            marker: Default::default(),
            place: Default::default(),
            asked: Default::default(),
            back: "0".into(),
            placed: None,
            root: (i32::MIN, 0),
            lit: String::new(),
            aiming: true,
            look: (None, 0),
            #[cfg(any(windows, target_os = "macos"))]
            arrived: None,
            #[cfg(any(windows, target_os = "macos"))]
            fresh: false,
        })
    }

    fn bind(&mut self, window: &mut Window, cx: &mut Context<Backplane>) -> Option<()> {
        let top = kicad_pane::top_of(window)?;
        if top == self.top {
            return Some(());
        }
        let container = nc::container_for(top, "sexcrandr")?;
        if self.container != 0 && container != self.container {
            nc::note_pane_on_screen(self.top, self.container, false);
            nc::move_frames(self.container, container);
            nc::destroy(self.container);
        }
        self.top = top;
        self.container = container;
        self.placed = None;
        let weak = cx.entity().downgrade();
        window.on_frame_drawn(move |w, cx| {
            weak.update(cx, |app, _| {
                let Some(p) = app
                    .screens
                    .studio
                    .child
                    .as_mut()
                    .filter(|p| p.container == container && p.top == top)
                else {
                    return false;
                };
                p.place(w);
                true
            })
            .unwrap_or(false)
        });
        Some(())
    }

    fn place(&mut self, w: &Window) {
        let Some(frame) = self.frame else { return };
        let rect = |b: &Bounds<Pixels>| {
            nc::pane_rect_from_f32(
                b.origin.x.into(),
                b.origin.y.into(),
                b.size.width.into(),
                b.size.height.into(),
                w.scale_factor(),
            )
        };
        let at = self
            .marker
            .lock()
            .unwrap()
            .and_then(|id| w.hitbox_drawn_after(id))
            .and_then(|(b, over)| {
                let r = rect(&b)?;
                let over = over
                    .iter()
                    .filter_map(rect)
                    .filter(|o| *o == r || (o.w >= 12 && o.h >= 12))
                    .collect::<Vec<_>>();
                let keep = nc::cut(r, &over);
                (!keep.is_empty()).then_some((r, keep))
            });
        if at == self.placed {
            return;
        }
        nc::note_pane_on_screen(self.top, self.container, at.is_some());
        if let Some((r, keep)) = &at {
            nc::place_shaped(
                self.container,
                Some(*r),
                Some(frame),
                None,
                Some(keep),
                &mut self.root,
            );
        } else {
            nc::place(self.container, None, None, None, &mut self.root);
        }
        if at.is_some() != self.placed.is_some() {
            // out of sight it rests, but for the picture that is waited for
            let _ = self
                .commands
                .send(if at.is_some() || !self.drawn { "1" } else { "0" }.into());
        }
        self.placed = at;
    }

    /// Tells it where the person has moved the light page's view to, so that its own first picture stands there too. True when it was told
    /// something new: a picture on its way is then of another view.
    fn aim(&mut self, look: Option<[f32; 7]>) -> bool {
        let Some([yaw, pitch, roll, dist, x, y, z]) = look else { return false };
        if !self.aiming || self.waiting || self.look.0 == look || self.look.1 >= AIMS {
            return false;
        }
        self.look = (look, self.look.1 + 1);
        self.commands
            .send(format!("look {yaw} {pitch} {roll} {dist} {x} {y} {z}\n")) // i18n-ok: renderer protocol
            .is_ok()
    }

    /// Names the scene to show. True when it has been told, or shows it already.
    fn show(&mut self, scene: &Path, dependencies: &[FileStamp], other: bool) -> bool {
        let modified = bp_plat::plat::file_stamp(scene).ok().flatten();
        if self.scene == scene
            && modified.is_some()
            && self.modified == modified
            && *self.dependencies == dependencies
        {
            return true;
        }
        // Older companion builds have no control pipe.
        if !self.embedded && !self.waiting {
            return false;
        }
        // One that is still at another board could answer for that one.
        if other && !self.waiting && !(self.says && self.ready()) {
            return false;
        }
        let Some(name) = scene.to_str().filter(|s| !s.contains(['\n', '\r']) && s.len() < 16000)
        else {
            return false;
        };
        self.scene = scene.into();
        self.modified = modified;
        if self.waiting || other {
            // the picture of another board is not shown for this one
            #[cfg(any(windows, target_os = "macos"))]
            {
                self.stream.image = None;
                self.arrived = None;
                self.fresh = false;
            }
            self.aiming = true;
            self.look = (None, 0);
            self.drawn = false;
            let _ = self.commands.send("1".into()); // it draws the first picture of this board unseen
            #[cfg(any(windows, target_os = "macos"))]
            {
                self.pictured = [false; 2];
            }
            self.waits = Instant::now();
        }
        self.waiting = false;
        self.commands.send(format!("load {name}\n")).is_ok() // i18n-ok: child IPC command
    }

    /// Gives the renderer the map of a net or a case, else the film of how the board warms, or takes away what it had. True when it has just been
    /// given a film.
    fn show_over(&mut self, film: Option<&Arc<Film>>, map: Option<&Rc<Map>>, hand: Option<&Live>) -> bool {
        // a circuit worked by hand goes before both, and where its parts stand goes after its picture
        let live = hand.and_then(|l| l.picture.clone());
        let (film, map) = if live.is_some() { (None, None) } else { (film, map) };
        let film = film.filter(|_| map.is_none());
        let same = self.live.as_ref().map(Arc::as_ptr) == live.as_ref().map(Arc::as_ptr);
        if same && self.film.as_ref().map(Arc::as_ptr) == film.map(Arc::as_ptr) && self.map.as_ref().map(Rc::as_ptr) == map.map(Rc::as_ptr) {
            return false;
        }
        let was = std::mem::replace(&mut self.live, live.clone());
        self.film = film.cloned();
        self.map = map.cloned();
        // a name of its own each time: the renderer may still be reading the one before
        self.given_n += 1;
        let text = live.as_ref().map(|l| l.as_bytes()).or(map.map(|m| m.raw.as_bytes())).or(film.map(|f| f.raw.as_bytes()));
        let file = text.zip(self.private.as_ref()).and_then(|(text, dir)| {
            let path = dir.join(format!("over-{}.json", self.given_n));
            std::fs::write(&path, text).ok()?;
            path.to_str()
                .filter(|p| !p.contains(['\n', '\r']))
                .map(String::from)
        });
        let given = file.is_some() && film.is_some();
        // one gives way to the next, slowly enough to see what changes
        let _ = self.commands.send("fade 0.9\n".into()); // i18n-ok: renderer protocol
        let _ = self.commands.send(match file {
            Some(path) if map.is_some() || live.is_some() => format!("map {path}\n"), // i18n-ok: renderer protocol
            Some(path) => format!("heat {path}\n"), // i18n-ok: renderer protocol
            None => "heat\n".into(),                // i18n-ok: renderer protocol
        });
        // what a hand left pressed or turned is as its model has it when the circuit goes
        if let Some(was) = was.filter(|_| live.is_none()) {
            let acts = serde_json::from_str::<Value>(&was).unwrap_or_default();
            for r in acts["acts"].as_array().into_iter().flatten().filter_map(|a| a["ref"].as_str()) {
                let _ = self.commands.send(format!("pose {r} 0 0\n")); // i18n-ok: renderer protocol
            }
        }
        for line in hand.filter(|_| live.is_some()).map(crate::screens::mgmt_live::given).into_iter().flatten() {
            let _ = self.commands.send(line + "\n");
        }
        given
    }

    fn tick(&mut self) -> bool {
        if let Some(how) = self.child.ended() {
            eprintln!("SexyRendr ended after {:?}: {how}", self.started.elapsed()); // i18n-ok: log
            return false;
        }
        if self.frame.is_none()
            && self.container != 0
            && let Some(id) = self.child.id()
        {
            self.frame = nc::adopt_window(id, self.container, self.top)
                .first()
                .copied();
            // It draws its first picture unseen: until then the pane shows the picture before, or the regular view.
            if self.frame.is_some() {
                self.adopted = Some(Instant::now());
                let _ = self.commands.send("1".into());
            }
        }
        if self.container != 0 {
            nc::discard_events_for(self.container);
        }
        // A renderer from before it said anything, its window included: taken as drawn soon after its window is there.
        if !self.waiting && mute(self.adopted, self.heard.load(Ordering::Relaxed)) {
            self.drawn = true;
        }
        // A software GPU can take longer to compile shaders before its first frame, and a processor that draws it all has other work too.
        let timeout = if super::gpuuse::studio_kind() == Some(super::gpuuse::Kind::Cpu) {
            240
        } else if cfg!(windows) || self.frame.is_some() {
            60
        } else {
            15
        };
        self.waiting || self.ready() || self.waits.elapsed() < Duration::from_secs(timeout)
    }
}

/// How long a renderer may say nothing before it counts as one that never does.
const MUTE: Duration = Duration::from_secs(4);

/// Whether a renderer whose window the pane took in then is one that never says anything.
fn mute(adopted: Option<Instant>, heard: bool) -> bool {
    !heard && adopted.is_some_and(|at| at.elapsed() > MUTE)
}

#[derive(Default)]
pub struct Studio {
    thread: String,
    key: String,
    pcb: String,
    local: bool,
    child: Option<ChildPane>,
    /// The renderer getting ready on another card, and the scenes Auto has weighed the two cards on (swap.rs).
    #[cfg(any(windows, target_os = "macos"))]
    next: Option<swap::Next>,
    #[cfg(any(windows, target_os = "macos"))]
    weighed: Vec<PathBuf>,
    /// The card to weigh against, and the pace it has to beat, once the view is left alone.
    #[cfg(any(windows, target_os = "macos"))]
    weigh: Option<(&'static str, super::gpuuse::Pace)>,
    job: String,
    request: u64,
    /// The last request for a scene: while it is `request`, the hub prepares one.
    scene: u64,
    /// The person's cancel until the hub answers it, which names the save that was being drawn: no check for a new one before.
    ended: u64,
    revision: Option<String>,
    checking: u64,
    pending_revision: Option<String>,
    missing: bool,
    checked: Option<Instant>,
    starts: std::collections::HashMap<u64, String>,
    force: bool,
    since: Option<Instant>,
    shot: usize,
    still: bool,
    high: bool,
    pub fallback: bool,
    /// Why there is no scene, where the hub can tell; else empty.
    pub why: String,
    /// The hub has no renderer at all (it is not part of the release), and whether the person pressed for it (`trouble`).
    absent: bool,
    pressed: bool,
    status: String,
    /// The last render ended without a picture, and what it was to be, and whether forced: Retry asks for that again.
    retry: bool,
    again: Option<(Ask, bool)>,
    forced: bool,
    /// The parts drawn as simple shapes, having no 3D model; empty when every part has its own.
    standins: String,
    /// Those of a picture on its way.
    coming: String,
    blob: String,
    /// What the picture `blob` was asked as, and the picture before it: that one stays on show until the next is here.
    drawn: Ask,
    before: Option<(String, Ask)>,
    /// The picture `blob` is on its way from the hub.
    loading: bool,
    /// SexyRendr draws this board, or is getting ready to. Otherwise the regular 3D view has the pane.
    on: bool,
    /// The hub has a renderer, so the choice is offered; `probing` is the request that asks. Kept when the board changes.
    offered: bool,
    probing: u64,
    /// The connection went before it was answered.
    unasked: bool,
    /// The boards (`here`) whose render was cancelled: coming back to one does not start another.
    stopped: std::collections::HashSet<String>,
    timer: u64,
    /// The hub's home, as it said with a scene: the renderer may be there.
    home: Option<PathBuf>,
    parked: Option<Instant>,
    /// The light page is on show in the renderer's place until it has a picture.
    pub(crate) covering: bool,
    /// The renderer cannot wait for a scene: it is started with one.
    cold: bool,
    /// The renderer on hand last showed another board.
    other: bool,
    /// The thread and board got ready last while 2D was on show.
    ahead: Option<(String, String)>,
    /// The question how far the hub's preparation is, when it was asked, and its last answer.
    staging: u64,
    staged: Option<Instant>,
    stage: Option<u64>,
    /// What the scene says of each part, by reference.
    parts: Arc<Parts>,
    /// The light page that stands in for the renderer.
    page: Option<Entity<SolidPage>>,
    width: f32,
    more: bool,
    film_bar: Option<Entity<FilmBar>>,
}

/// How the renderer is told of the background the 3D pages have (`Backdrop::resolve`): its dark studio, its light one, or that in a colour.
fn studio_back(mode: &str, rgb: u32, light_theme: bool) -> String {
    match mode {
        "custom" => format!("{rgb:06x}"),
        "light" => "1".into(),
        "dark" => "0".into(),
        _ => u8::from(light_theme).to_string(),
    }
}

/// The menu of a right click: on a part, what can be done with it; anywhere, the background and the picture. `views`: the pages there are.
fn menu_items(name: &str, part: Option<&Part>, pcb: &str, views: &[&str], back: &str, closer: Option<&str>) -> Vec<ctxmenu::Item> {
    let does = |label: String, action: &str| ctxmenu::item(&label, ctxmenu::LOCAL_STUDIO, action, false);
    let mut items = Vec::new();
    if !name.is_empty() {
        let of = |key: &str| tf(key, &[("part", name.into())]);
        let mut about = vec![format!("- Selected ref: {name}")]; // i18n-ok: structured agent prompt context
        if let Some(p) = part {
            for (what, value) in [("Value", &p.value), ("Footprint", &p.footprint), ("3D model", &p.model)] { // i18n-ok: structured agent prompt context
                if !value.is_empty() {
                    about.push(format!("- {what}: {value}")); // i18n-ok: joins translated words
                }
            }
        }
        if !pcb.is_empty() {
            about.push(format!("- Board: {pcb}")); // i18n-ok: structured agent prompt context
        }
        let about = about.join("\n");
        for (kind, key) in [("board", "sexcrandr.menu.board"), ("schematic", "sexcrandr.menu.schematic")] {
            if views.contains(&kind) {
                items.push(does(of(key), &format!("view:{kind}")));
            }
        }
        if let Some(closer) = closer {
            items.push(does(of("sexcrandr.menu.closer"), closer));
        }
        items.push(ctxmenu::item(&of("sexcrandr.menu.ask"), ctxmenu::LOCAL_ASK_AI, &about, false));
        items.push(ctxmenu::item(&of("sexcrandr.menu.copy"), ctxmenu::LOCAL_COPY, &about, false));
    }
    items.push(does(t("viewer.fit"), "fit"));
    for (mode, key) in [("light", "sexcrandr.menu.back.light"), ("dark", "sexcrandr.menu.back.dark"), ("auto", "sexcrandr.menu.back.auto")] {
        let tick = if back == mode { "✓ " } else { "" };
        items.push(does(format!("{tick}{}", t(key)), mode));
    }
    let tick = if back == "custom" { "✓ " } else { "" };
    items.push(does(format!("{tick}{}", t("sexcrandr.menu.back.pick")), ctxmenu::BACKDROP));
    items
}

/// What a click on a part shows of it.
#[derive(Debug, Default, PartialEq)]
struct Part {
    value: String,
    model: String,
    footprint: String,
    /// It has no 3D model and is drawn from its footprint.
    simple: bool,
}
type Parts = std::collections::HashMap<String, Part>;

fn parts_of(scene: &Value) -> Parts {
    let simple: std::collections::HashSet<&str> =
        scene["fallback_models"]["generated_refs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let word = |v: &Value| v.as_str().unwrap_or("").trim().to_owned();
    scene["components"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let name = word(&c["ref"]);
            let part = Part {
                value: word(&c["value"]),
                model: word(&c["model"]),
                footprint: word(&c["footprint"]),
                simple: simple.contains(name.as_str()),
            };
            (name, part)
        })
        .collect()
}

/// How solid the renderer's first picture is, by how long it has been on the screen.
#[cfg(any(windows, target_os = "macos", test))]
fn faded(shown: Option<Duration>) -> f32 {
    let past = shown.map_or(1.0, |d| (d.as_secs_f32() / FADE.as_secs_f32()).min(1.0));
    past * past * (3.0 - 2.0 * past)
}

/// How far the renderer's picture is, over the place it will take.
fn making_sign((what, done): (String, f32), light: bool) -> Div {
    let c = |n: &str| theme::color(light, n);
    div().absolute().bottom(px(20.)).left_0().w_full().flex().justify_center().child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .w(px(400.))
            .max_w(relative(0.9))
            .px_3()
            .py_2()
            .bg(c("raise"))
            .border_1()
            .border_color(c("line"))
            .text_color(c("text"))
            .child(div().whitespace_normal().child(what))
            .child(div().h(px(5.)).w_full().bg(c("line")).child(div().h_full().w(relative(done)).bg(c("accent")))),
    )
}

/// The line over the light page and how full its bar is: the hub's step, then the renderer taking the scene in.
fn making(stage: Option<u64>, given: bool) -> (String, f32) {
    let step = if given { STEPS } else { stage.unwrap_or(0).min(STEPS - 1) };
    let what = match step {
        0 => return (format!("{}…", t("sexcrandr.making")), 0.02),
        1 => t("sexcrandr.make.board"),
        2 => t("sexcrandr.make.parts"),
        3 => t("sexcrandr.make.surfaces"),
        4 | 5 => t("sexcrandr.make.solder"),
        _ => t("sexcrandr.make.light"),
    };
    let line = format!("{} · {what} {step}/{STEPS}", t("sexcrandr.making")); // i18n-ok: joins translated words
    (line, (step as f32 - 0.5) / STEPS as f32)
}

fn standins(r: &Value) -> String {
    let n = r["count"].as_u64().unwrap_or(0);
    if n == 0 {
        return String::new();
    }
    let refs: Vec<&str> = r["refs"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let more = if n > refs.len() as u64 { "…" } else { "" };
    let parts = format!("{}{more}", refs.join(", "));
    let key = if r["library"] == true { "sexcrandr.standins.library" } else { "sexcrandr.standins" };
    crate::i18n::tf(key, &[("n", n.into()), ("parts", parts.as_str().into())])
}

/// The corner's line: the renderer's status, which stays once a picture is done, and the parts drawn without a model.
fn badge(status: &str, standins: &str) -> String {
    [status, standins].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn pcb_key(key: &str) -> Option<&str> {
    let file = key.splitn(3, '|').nth(2)?;
    (file.is_empty() || file.to_ascii_lowercase().ends_with(".kicad_pcb")).then_some(key)
}

/// The board whose 2D page is on show ("" for the project's own), when its 3D is not: that is likely to be asked for next.
fn flat_board(v: &Value) -> Option<&str> {
    fn file(key: &Value) -> &str {
        let file = key.as_str().and_then(|k| k.splitn(3, '|').nth(2)).unwrap_or("");
        if file.to_ascii_lowercase().ends_with(".kicad_pcb") { file } else { "" }
    }
    if crate::screens::viewer::is_tiled(v) {
        let tiles = v["tiles"].as_object()?;
        let row = tiles.values().find(|r| matches!(r["kind"].as_str(), Some("board" | "schematic")))?;
        return (!tiles.values().any(|r| r["kind"] == "3d")).then(|| file(&row["key"]));
    }
    match v["open"].as_str()? {
        "board" | "schematic" => Some(file(&v["key"])),
        "split" => Some(file(&v["panes"][1]["key"])),
        _ => None,
    }
}

fn board_key(v: &Value) -> Option<&str> {
    let key = match v["open"].as_str()? {
        "3d" => v["key"].as_str()?,
        "split" => v["panes"][2]["key"].as_str()?,
        _ => return None,
    };
    pcb_key(key)
}

/// What the hub says of a board that was not prepared, in words for the page.
fn why_not(reply: &Value) -> String {
    let w = if reply["why"].is_object() { &reply["why"] } else { &reply["result"]["why"] }; // of a scene, or of a picture made by the hub
    match (w["why"].as_str(), w["board"].as_str(), w["kicad"].as_str()) {
        (Some("newer"), Some(board), Some(kicad)) => tf("sexcrandr.newer", &[("board", board.into()), ("kicad", kicad.into())]),
        _ => String::new(),
    }
}

/// What a capture was asked as: a still of its own, in full size, and its camera.
type Ask = (bool, bool, usize);

/// What the 3D page draws for a board: the choice of renderer, and SexyRendr's picture when it has one. Without a picture the page
/// draws its regular 3D view.
#[derive(Default)]
pub struct Pane {
    pub choice: Option<AnyElement>,
    pub picture: Option<AnyElement>,
}

impl Studio {
    /// A line for the renderer on show.
    pub fn tell(&self, line: &str) {
        if let Some(p) = &self.child {
            let _ = p.commands.send(format!("{line}\n")); // i18n-ok: renderer protocol
        }
    }
    /// Whether its picture is up.
    pub fn up(&self) -> bool {
        self.parked.is_none() && self.child.as_ref().is_some_and(ChildPane::ready)
    }
    /// Whether the 3D page is SexyRendr's: it alone draws a net's map or a case's.
    pub fn draws(&self) -> bool {
        self.child.is_some() && self.parked.is_none()
    }
    pub fn reclaim(&self, window: &Window) {
        if let Some(p) = &self.child {
            if p.container != 0 && nc::has_live_focus(p.container) {
                if let Some(top) = kicad_pane::top_of(window) {
                    nc::hand_back(top);
                }
            }
        }
    }

    pub fn rehome(&mut self, w: &mut Window, cx: &mut Context<Backplane>) {
        if let Some(p) = self.child.as_mut() {
            let _ = p.bind(w, cx);
        }
    }
    fn ask(&mut self, tx: &tokio::sync::mpsc::Sender<Command>, action: &str) {
        let tag = NEXT.fetch_add(1, Ordering::Relaxed);
        let p = json!({"action":action,"thread":self.thread,"pcb":self.pcb,"job":self.job,
            "force":self.force,"shot":SHOTS[self.shot],"mode":"pathtrace","high":self.high});
        if tx
            .try_send(Command::Ask("sexcrandr.pane".into(), p, tag))
            .is_err()
        {
            self.fail();
            return;
        }
        if action == "start" {
            self.starts.insert(tag, self.thread.clone());
        }
        if matches!(action, "scene" | "start") {
            self.forced = std::mem::take(&mut self.force);
        }
        if action == "scene" {
            times(["3D asks for the scene", "3D asks for the scene again, by hand"][usize::from(self.forced)]); // i18n-ok: log
            self.scene = tag;
        }
        self.request = tag;
        self.since = Some(Instant::now());
    }
    /// Asks how far the preparation is while its scene is awaited.
    fn ask_stage(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        let wait = Duration::from_millis(if self.staging == 0 { 500 } else { 5000 });
        if self.request == 0
            || !self.local
            || self.still
            || self.parked.is_some()
            || self.staged.is_some_and(|at| at.elapsed() < wait)
        {
            return;
        }
        let tag = NEXT.fetch_add(1, Ordering::Relaxed);
        let args = json!({"action":"stage","thread":self.thread,"pcb":self.pcb});
        if tx.try_send(Command::Ask("sexcrandr.pane".into(), args, tag)).is_ok() {
            (self.staging, self.staged) = (tag, Some(Instant::now()));
        }
    }
    // A revision check never blocks camera commands or supersedes a render.
    // Its tag is retired on a new request, park, or board switch.
    fn watch(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        let Some(revision) = &self.revision else {
            return;
        };
        if self.request != 0
            // (an answer that never comes does not end the watch)
            || (self.ended != 0 && self.checked.is_none_or(|at| at.elapsed() < Duration::from_secs(10)))
            || (!self.job.is_empty() && self.blob.is_empty())
            || self.parked.is_some()
            || self.fallback
            || self.checked.is_some_and(|at| {
                at.elapsed() < Duration::from_millis(if self.checking == 0 { 550 } else { 5000 })
            })
        {
            return;
        }
        let tag = NEXT.fetch_add(1, Ordering::Relaxed);
        let args =
            json!({"action":"revision","revision":revision,"thread":self.thread,"pcb":self.pcb});
        if tx
            .try_send(Command::Ask("sexcrandr.pane".into(), args, tag))
            .is_ok()
        {
            self.checking = tag;
            self.checked = Some(Instant::now());
        }
    }

    fn watch_answer(&mut self, tx: &tokio::sync::mpsc::Sender<Command>, phase: &str) -> bool {
        self.checking = 0;
        match phase {
            "changed" => {
                times("a file the scene was made from has changed"); // i18n-ok: log
                self.start(tx)
            }
            "board" if !self.missing => {
                if !self.job.is_empty() {
                    self.ask(tx, "cancel");
                    self.request = 0;
                    self.job.clear();
                }
                self.retry = false;
                self.missing = true;
                self.revision = Some(String::new());
                self.status = t("android.viewer.noboard");
                self.blob.clear();
                self.before = None;
                if let Some(p) = &self.child {
                    *p.marker.lock().unwrap() = None;
                }
            }
            _ => return false,
        }
        true
    }

    fn retire_stale(
        &mut self,
        tx: &tokio::sync::mpsc::Sender<Command>,
        id: u64,
        reply: &Value,
    ) -> bool {
        let owner = self.starts.remove(&id);
        if self.request != id {
            if let (Some(thread), Some(job)) = (owner, reply["result"]["job"].as_str()) {
                let mut stale = Studio {
                    thread,
                    job: job.into(),
                    ..Default::default()
                };
                stale.ask(tx, "cancel");
            }
            return true;
        }
        false
    }
    /// Whether the 3D page says the renderer did not start: not when there is none to start, unless the person asked for it.
    pub fn trouble(&self) -> bool {
        self.fallback && (!self.absent || self.pressed)
    }
    fn fail(&mut self) {
        self.child = None;
        self.request = 0;
        self.before = None;
        self.status.clear();
        self.fallback = true;
    }
    /// What was cancelled had prepared this save of the board: it is not taken for a new one.
    fn saw(&mut self, id: u64, reply: &Value) {
        if (id == self.ended || id == self.scene) && self.request == 0 && self.revision.is_some()
            && let Some(prepared) = reply["result"]["revision"].as_str()
        {
            self.revision = Some(prepared.into());
            self.checking = 0; // a check still out asked about the save before: its answer would start this one again
        }
        if id == self.ended {
            self.ended = 0;
        }
    }
    fn home(&self) -> Option<PathBuf> {
        self.home.clone().or_else(hub_home)
    }
    fn here(&self) -> String {
        format!("{}|{}", self.thread, self.key)
    }
    /// The hub stops what it does for this board: a capture, or a scene in preparation (a request without a job).
    fn stop(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) -> u64 {
        let mut told = 0;
        if !self.job.is_empty() || (self.request != 0 && self.request == self.scene) {
            self.ask(tx, "cancel");
            told = self.request;
        }
        self.request = 0;
        self.ended = 0;
        self.job.clear();
        self.status.clear();
        self.retry = false;
        told
    }
    /// Back to the picture there was before the render that ended without one.
    fn restore(&mut self) {
        self.again = Some(((self.still, self.high, self.shot), self.forced || self.force));
        if self.child.as_ref().is_some_and(|p| p.board != self.key) {
            self.child = None;
        }
        if self.child.as_ref().is_some_and(ChildPane::ready) {
            (self.still, self.high) = (false, false);
            self.blob.clear();
        } else {
            if let Some((blob, drawn)) = self.before.take() {
                (self.blob, self.drawn) = (blob, drawn);
            }
            if !self.blob.is_empty() {
                (self.still, self.high, self.shot) = self.drawn;
            }
        }
    }
    /// A render ended without a picture, with the one before still there: why, and Retry.
    fn broke(&mut self, why: String) {
        self.job.clear();
        self.restore();
        self.status = why;
        self.retry = true;
    }
    /// The connection ended, and with it every answer still to come.
    fn lost(&mut self) {
        self.starts.clear();
        (self.checking, self.ended) = (0, 0);
        self.unasked |= std::mem::take(&mut self.probing) != 0;
        let waited = self.request != 0 || (!self.job.is_empty() && self.blob.is_empty());
        self.request = 0;
        self.job.clear();
        if self.on && !self.fallback && waited {
            self.broke(capture_label("error", &t("notify.failed")));
        }
    }
    /// Whether a render or its scene is under way: what Cancel ends.
    fn pending(&self) -> bool {
        self.on
            && !self.fallback
            && (self.request != 0
                || self.loading
                || (!self.job.is_empty() && self.blob.is_empty())
                || self.child.as_ref().is_some_and(|p| !p.ready()))
    }
    /// Cancel: the picture before this render stays, and a save it was for is not rendered again. With none, the regular view has the pane.
    fn cancel(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        let told = self.stop(tx);
        self.ended = told;
        self.checking = 0;
        self.fallback = false;
        if let Some(attempted) = self.pending_revision.take() {
            self.revision = Some(attempted);
        }
        self.checked = Some(Instant::now());
        if std::mem::take(&mut self.loading) {
            self.blob.clear();
        }
        self.restore();
        self.again = None;
        if self.blob.is_empty() && !self.child.as_ref().is_some_and(ChildPane::ready) {
            self.regular(tx);
            self.stopped.insert(self.here());
        }
    }
    /// The regular 3D view takes the pane.
    fn regular(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        self.stop(tx);
        (self.child, self.before, self.revision, self.pending_revision) = (None, None, None, None);
        self.blob.clear();
        self.standins.clear();
        (self.on, self.fallback, self.still, self.high, self.loading, self.missing, self.more) = Default::default();
        (self.checking, self.shot) = (0, 0);
        // the choice stays there, also when a render was the first thing the window asked of the hub
        if !self.offered && self.probing == 0 {
            self.probe(tx);
        }
    }
    /// Look after what runs: the program, a request without an answer, a capture's progress. False when there is nothing to look after.
    fn tick(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) -> bool {
        // one set aside, or made ready ahead of 3D, is looked after until its time is up
        if self.fallback || (!self.on && self.parked.is_none()) {
            return false;
        }
        self.ask_stage(tx);
        if self.child.as_mut().is_some_and(|p| !p.tick()) {
            if self.parked.is_some() {
                self.clear(tx);
                return false;
            }
            if self.child.take().is_some_and(|p| p.waiting) {
                // one that knows no --wait has left: it is started with the scene
                self.cold = true;
                return true;
            }
            // a still being made does not need it
            if !self.still {
                self.fail();
                return true;
            }
        }
        if self.request != 0 {
            // an open view goes on while its next scene is made, however long that takes; the hub gives a preparation 5 minutes itself
            let patience = Duration::from_secs(if self.request == self.scene { 330 } else { 120 });
            if self.child.is_none() && self.since.is_some_and(|s| s.elapsed() > patience) {
                self.stop(tx);
                self.fail();
            }
        } else if !self.job.is_empty() && self.blob.is_empty() {
            self.ask(tx, "poll");
        } else {
            // a finished picture is still watched for a save of the board
            return self.child.is_some() || self.revision.is_some();
        }
        true
    }
    /// Ask whether the hub has a renderer, without starting one.
    fn probe(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        let tag = NEXT.fetch_add(1, Ordering::Relaxed);
        let p = json!({"action":"status","quick":true,"thread":self.thread,"pcb":self.pcb});
        if tx.try_send(Command::Ask("sexcrandr.pane".into(), p, tag)).is_ok() {
            self.probing = tag;
        }
    }
    fn clear(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        self.stop(tx);
        // A start can finish after switching boards. Its reply still needs
        // the original owner to release the hub's single capture slot.
        let starts = std::mem::take(&mut self.starts);
        let stopped = std::mem::take(&mut self.stopped);
        *self = Self {
            starts,
            cold: self.cold,
            ahead: self.ahead.take(),
            #[cfg(any(windows, target_os = "macos"))]
            weighed: std::mem::take(&mut self.weighed),
            stopped,
            offered: self.offered,
            unasked: self.unasked,
            home: self.home.take(),
            ..Default::default()
        };
    }
    /// Sets the renderer aside when 3D is left: starting it again takes seconds, on every visit. Returns false when there is none to keep.
    fn park(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) -> bool {
        if self.child.is_none() || self.still {
            return false;
        }
        let Some(child) = self.child.take() else { return false };
        // an answer still to come is for nobody; the hub keeps the scene it makes
        let (thread, key) = (std::mem::take(&mut self.thread), std::mem::take(&mut self.key));
        let (local, width, timer) = (self.local, self.width, self.timer);
        // Settings cover 3D: the renderer of the card chosen there goes on getting ready behind them
        #[cfg(any(windows, target_os = "macos"))]
        let other = (self.next.take(), self.weigh.take());
        self.clear(tx);
        #[cfg(any(windows, target_os = "macos"))]
        {
            (self.next, self.weigh) = other;
        }
        (self.thread, self.key, self.local, self.width) = (thread, key, local, width);
        self.timer = timer; // it ends the wait
        let p = self.child.insert(child);
        p.generation = 0;
        *p.marker.lock().unwrap() = None;
        self.parked = Some(Instant::now());
        true
    }
    fn start(&mut self, tx: &tokio::sync::mpsc::Sender<Command>) {
        self.checking = 0;
        (self.staging, self.staged, self.stage) = (0, None, None);
        self.stop(tx);
        self.again = None;
        if !self.local {
            self.child = None;
        }
        self.on = true;
        self.stopped.remove(&self.here());
        let (blob, loading) = (std::mem::take(&mut self.blob), std::mem::take(&mut self.loading));
        // one that has not arrived yet was never on show
        if !blob.is_empty() && !loading {
            self.before = Some((blob, self.drawn));
        }
        self.fallback = false;
        self.why.clear();
        self.absent = false;
        self.status = t("sexcrandr.starting");
        self.ask(
            tx,
            if self.local && !self.still {
                "scene"
            } else {
                "status"
            },
        );
    }
}

impl Backplane {
    pub(crate) fn studio_close(&mut self) {
        self.screens.studio.clear(&self.tx);
    }
    pub(crate) fn studio_leave_editor(&mut self, cx: &mut Context<Self>) {
        if self.kicad_for(&self.data["thread"], cx).is_some() {
            self.kicad_view(cx);
        }
    }

    pub(crate) fn studio_action(&mut self, action: &str, cx: &mut Context<Self>) {
        // the background is one setting for every 3D page, and it is remembered
        if matches!(action, "dark" | "light" | "auto") {
            self.local_press("viewer-bg", action, cx);
            return;
        }
        if let Some(kind) = action.strip_prefix("view:") {
            self.rail_press("view-kind", kind, cx);
            return;
        }
        if action.starts_with("zoom ") {
            if let Some(p) = &self.screens.studio.child {
                let _ = p.commands.send(format!("{action}\n"));
            }
            return;
        }
        let st = &mut self.screens.studio;
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(p) = &mut st.child
            && let Some(commands) = p.stream.dials.act(action)
        {
            let _ = p.commands.send(commands);
            cx.notify();
            return;
        }
        #[cfg(any(windows, target_os = "macos"))]
        if matches!(
            action,
            "dof" | "mat" | "realtime" | "trace" | "ev-" | "ev+" | "f-" | "f+"
        ) && let Some(p) = &mut st.child
        {
            p.stream_action(action);
            cx.notify();
            return;
        }
        if action == "more" {
            st.more = !st.more;
            if let Some(frame) = st.child.as_ref().and_then(|p| p.frame) {
                nc::focus(frame);
            }
            cx.notify();
            return;
        }
        st.more = false;
        if matches!(action, "movie" | "movie-stop") {
            if let Some(p) = &mut st.child {
                if action == "movie-stop" {
                    let _ = p.commands.send("film stop\n".into()); // i18n-ok: renderer protocol
                } else if p.movie.is_none()
                    && let Some((movie, line)) = movie::Movie::begin()
                {
                    p.movie = Some(movie);
                    let _ = p.commands.send(line);
                }
            }
            cx.notify();
            return;
        }
        let shown = self.studio_shown();
        let st = &mut self.screens.studio;
        if matches!(action, "regular" | "open") {
            let choice = if action == "open" { "sexyrendr" } else { "regular" }; // i18n-ok: stored setting
            if self.local.board_3d != choice {
                self.local.board_3d = choice.into();
                self.local.save();
            }
        }
        match action {
            "regular" => st.regular(&self.tx),
            "cancel" => st.cancel(&self.tx),
            _ => {}
        }
        if matches!(action, "regular" | "cancel") {
            cx.notify();
            return;
        }
        if SHOTS.contains(&action)
            || matches!(action, "fit" | "ortho" | "inspector" | "export" | "copy")
        {
            if let Some(p) = &mut st.child {
                #[cfg(any(windows, target_os = "macos"))]
                p.stream_action(action);
                #[cfg(not(any(windows, target_os = "macos")))]
                let _ = p.commands.send(format!("{action}\n"));
                if let Some(frame) = p.frame {
                    nc::focus(frame);
                }
            } else if let Some(i) = SHOTS.iter().position(|&v| v == action) {
                st.shot = i;
                st.start(&self.tx);
            }
            cx.notify();
            return;
        }
        self.studio_leave_editor(cx);
        let st = &mut self.screens.studio;
        st.pressed = true;
        // chosen again where it already draws, or is about to: nothing to start
        if shown && action == "open" && st.on && !st.fallback && !st.retry && !(st.still && st.local) {
            cx.notify();
            return;
        }
        match action {
            "next" => st.shot = (st.shot + 1) % SHOTS.len(),
            "refresh" => {
                st.force = true;
                self.screens.images.retry();
            }
            "png" => {
                st.high = true;
                st.still = true;
            }
            "retry" => {
                if let Some(((still, high, shot), force)) = st.again.take() {
                    (st.still, st.high, st.shot, st.force) = (still, high, shot, force);
                }
            }
            _ => {
                st.high = false;
                st.still = false;
                st.shot = 0;
            }
        }
        if shown {
            st.start(&self.tx);
        } else {
            let st = &mut self.screens.studio;
            // A live view kept for a quick return is taken up again. Anything else starts when the page draws its board.
            if !st.thread.is_empty() && (st.parked.is_none() || action == "png") {
                let asked = (st.still, st.high, st.shot, st.force);
                st.clear(&self.tx);
                (st.still, st.high, st.shot, st.force) = asked;
            }
            st.pressed = true;
            self.rail_press("view-kind", "3d", cx);
        }
        if self.screens.detach.window.is_some() {
            self.viewer_show_window(cx);
        }
        cx.notify();
    }

    fn studio_menu(&mut self, at: Point<Pixels>, name: &str, cx: &mut Context<Self>) {
        let viewer = &self.data["thread"]["viewer"];
        let views: Vec<&str> = ["board", "schematic"].into_iter().filter(|k| crate::ui::rail_enabled(viewer, k)).collect();
        let st = &self.screens.studio;
        #[cfg(any(windows, target_os = "macos"))]
        let closer = st.child.as_ref().and_then(|p| p.closer(at));
        #[cfg(not(any(windows, target_os = "macos")))]
        let closer: Option<String> = None;
        let items = menu_items(name, st.parts.get(name), &st.pcb, &views, &self.local.viewer_bg, closer.as_deref());
        self.ctx_open(at, items, cx);
    }

    pub(crate) fn studio_answer(&mut self, id: u64, reply: &Value, cx: &mut Context<Self>) -> bool {
        if id >> 48 != 0x5352 {
            return false;
        }
        let st = &mut self.screens.studio;
        if st.checking == id {
            st.pending_revision = reply["result"]["revision"].as_str().map(String::from);
            if st.watch_answer(&self.tx, reply["result"]["phase"].as_str().unwrap_or("")) {
                cx.notify();
            }
            return true;
        }
        if st.staging == id {
            st.staging = 0;
            // nothing at work yet, or no longer: the last step stands
            if let Some(step) = reply["result"]["step"].as_u64().filter(|_| st.request != 0)
                && st.stage.is_none_or(|was| was < step)
            {
                st.stage = Some(step);
                cx.notify();
            }
            return true;
        }
        let r = &reply["result"];
        let phase = r["phase"].as_str().unwrap_or_default();
        if st.probing == id {
            st.probing = 0;
            st.offered = phase == "ready";
            cx.notify();
            return true;
        }
        st.saw(id, reply);
        if st.retire_stale(&self.tx, id, reply) {
            return true;
        }
        st.request = 0;
        st.why = why_not(reply);
        if phase.is_empty() {
            eprintln!("SexyRendr: {}", reply["error"].as_str().unwrap_or("no answer")); // i18n-ok: log
        }
        st.absent = r["absent"] == true;
        st.offered = !st.absent && (st.offered || matches!(phase, "ready" | "scene"));
        if let Some(job) = r["job"].as_str() {
            st.job = job.into();
        }
        if matches!(phase, "scene" | "done") {
            st.revision = r["revision"].as_str().map(String::from);
            let missing = standins(&r["standins"]);
            if phase == "scene" {
                st.standins = missing;
            } else {
                st.coming = missing;
            }
            st.missing = false;
            st.pending_revision = None;
        }
        match phase {
            "scene" if st.local && !st.still => {
                times("the scene is here"); // i18n-ok: log
                if st.pcb.is_empty()
                    && let Some(pcb) = r["pcb"].as_str()
                {
                    st.pcb = pcb.into();
                }
                let dependencies: Vec<FileStamp> =
                    serde_json::from_value(r["dependencies"].clone()).unwrap_or_default();
                let scene = r["scene"]
                    .as_str()
                    .map(Path::new)
                    .filter(|p| p.is_absolute() && p.is_file());
                // set apart when it was kept for another board
                let other = std::mem::take(&mut st.other);
                let reused = scene
                    .zip(st.child.as_mut())
                    .is_some_and(|(s, p)| p.show(s, &dependencies, other || p.board != st.key));
                if let Some(home) = r["home"].as_str() {
                    st.home = Some(home.into());
                }
                if !reused {
                    let home = st.home();
                    st.child = scene.and_then(|path| ChildPane::start(Some(path), home.as_deref(), cx));
                }
                if let Some(path) = scene.map(Path::to_owned) {
                    // what a click on a part says of it
                    let key = st.key.clone();
                    cx.spawn(async move |weak, cx| {
                        let read = async move {
                            let bytes = std::fs::read(path).ok()?;
                            Some(parts_of(&serde_json::from_slice::<Value>(&bytes).ok()?))
                        };
                        let Some(parts) = cx.background_executor().spawn(read).await else { return };
                        let _ = weak.update(cx, |app, cx| {
                            if app.screens.studio.key == key {
                                app.screens.studio.parts = Arc::new(parts);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }
                if let Some(child) = &mut st.child {
                    child.generation = id;
                    child.board = st.key.clone();
                    child.dependencies = Arc::new(dependencies);
                } else {
                    st.still = true;
                    st.revision = None;
                    st.start(&self.tx);
                }
            }
            "" | "failed" | "board" if st.revision.is_some() => {
                // A save may race the exporter. Keep the session and its
                // controls alive. Retry on the next edit, not in a tight loop.
                if let Some(attempted) = st.pending_revision.take() {
                    st.revision = Some(attempted);
                }
                st.checked = Some(Instant::now());
                st.broke(capture_label("error", &t("notify.failed")));
            }
            _ if st.local && !st.still && st.why.is_empty() => {
                // Even loopback hubs may have a different filesystem or no
                // local scene. Give the headless API a chance before the mesh.
                st.still = true;
                st.start(&self.tx);
            }
            "ready" => st.ask(&self.tx, "start"),
            "done" => {
                st.status.clear();
                st.blob = r["blob"]
                    .as_str()
                    .filter(|s| {
                        s.strip_prefix("/blob/").is_some_and(|v| {
                            !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric())
                        })
                    })
                    .unwrap_or_default()
                    .into();
                st.drawn = (st.still, st.high, st.shot);
                st.loading = true;
                if st.blob.is_empty() {
                    st.broke(capture_label("error", &t("notify.failed")));
                }
            }
            "busy" => {
                st.broke(capture_label("busy", &t("gpui.keybinds.busy")));
            }
            "failed" | "unavailable" | "board" | "cancelled" | "" => st.fail(),
            _ if !st.job.is_empty() => {
                let mut label = match phase {
                    "parts" | "geometry" | "maps" | "solder" => t(&format!("sexcrandr.{phase}")),
                    "denoise" | "encode" => capture_label(phase, &t("mech.rendering")),
                    _ => capture_label("render", &t("mech.rendering")),
                };
                if let (Some(i), Some(n)) = (r["step"].as_u64(), r["total"].as_u64()) {
                    label.push_str(&format!(" {i}/{n}"));
                }
                // the save it draws: cancelled now, that one is not rendered again
                if let Some(prepared) = r["revision"].as_str() {
                    st.pending_revision = Some(prepared.into());
                }
                st.status = label;
            }
            _ => st.fail(),
        }
        cx.notify();
        true
    }

    fn studio_tick(&mut self, cx: &mut Context<Self>) {
        let st = &mut self.screens.studio;
        if st.timer != 0 {
            return;
        }
        let timer = NEXT.fetch_add(1, Ordering::Relaxed);
        st.timer = timer;
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                if !weak
                    .update(cx, |app, cx| {
                        if app.screens.studio.timer != timer {
                            return false;
                        }
                        #[cfg(any(windows, target_os = "macos"))]
                        app.studio_next_tick(cx);
                        let st = &mut app.screens.studio;
                        if st
                            .parked
                            .is_some_and(|at| at.elapsed() >= PARKED)
                        {
                            st.clear(&app.tx);
                            return false;
                        }
                        st.watch(&app.tx);
                        let was = (st.fallback, st.child.as_ref().is_some_and(ChildPane::ready));
                        let goes_on = st.tick(&app.tx);
                        if was != (st.fallback, st.child.as_ref().is_some_and(ChildPane::ready)) {
                            cx.notify();
                        }
                        if !goes_on {
                            st.timer = 0;
                            return false;
                        }
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// Whether the page `v` has a 3D view of the board the studio is bound to; `seen`: one that is drawn, not behind a maximized tile.
    fn studio_has(&self, v: &Value, seen: bool) -> bool {
        let st = &self.screens.studio;
        if crate::screens::viewer::is_tiled(v) {
            let max = v["layout"]["maximized"].as_str();
            v["tiles"].as_object().is_some_and(|tiles| {
                tiles.iter().any(|(id, row)| {
                    row["kind"] == "3d"
                        && (!seen || max.is_none_or(|m| m == id.as_str()))
                        && self.screens.plots.tile_keys(id).first() == Some(&st.key)
                })
            })
        } else {
            board_key(v) == Some(&st.key)
                && (!seen || v["open"] != "split" || crate::screens::viewer::split_visible().contains(&"3d"))
        }
    }

    /// Whether the studio's board is on the page now, so that a press acts there.
    fn studio_shown(&self) -> bool {
        let (st, th) = (&self.screens.studio, &self.data["thread"]);
        !st.thread.is_empty()
            && st.parked.is_none()
            && attach::raw_id(th["id"].as_str().unwrap_or("")) == st.thread
            && !th["diff"].is_object()
            && self.studio_has(&th["viewer"], true)
    }

    /// The connection to the hub ended.
    pub(crate) fn studio_lost(&mut self) {
        self.screens.studio.lost();
    }

    pub(crate) fn studio_sync(&mut self) {
        let st = &self.screens.studio;
        if st.thread.is_empty() {
            return;
        }
        let th = &self.data["thread"];
        let v = &th["viewer"];
        // One bounded warm slot. The normal frame callback hides the native
        // surface, and studio_tick continues reaping the process until it expires.
        let away = !self.studio_has(v, false)
            || attach::raw_id(th["id"].as_str().unwrap_or("")) != st.thread
            || th["diff"].is_object();
        if away && st.parked.is_none() {
            self.studio_park();
        }
    }

    /// Has the hub prepare the scene of a board that is open in 2D, and starts the renderer beside it: the first 3D of a board
    /// takes seconds that pass here while the board is looked at. A scene already made costs nothing.
    pub(crate) fn studio_ahead(&mut self, cx: &mut Context<Self>) {
        let th = &self.data["thread"];
        if !crate::screens::viewer::is_open(th) || th["diff"].is_object() {
            return;
        }
        let Some(pcb) = flat_board(&th["viewer"]) else { return };
        let thread = attach::raw_id(th["id"].as_str().unwrap_or(""));
        let st = &self.screens.studio;
        if thread.is_empty() || st.ahead.as_ref().is_some_and(|(t, p)| t == thread && p == pcb) {
            return;
        }
        let local = self.screens.offers.on_home.is_none()
            && self.screens.attacher.target.as_ref().is_some_and(|t| kicad_pane::local(Some(&t.addr), th))
            && program(st.home().as_deref()).is_some();
        if !local {
            return;
        }
        let board = (thread.to_owned(), pcb.to_owned());
        self.screens.studio.ahead = Some(board.clone());
        cx.spawn(async move |weak, cx| {
            // the 2D page comes first
            cx.background_executor().timer(AHEAD).await;
            let _ = weak.update(cx, |app, cx| {
                let th = &app.data["thread"];
                let here = attach::raw_id(th["id"].as_str().unwrap_or("")) == board.0;
                let st = &mut app.screens.studio;
                if st.ahead.as_ref() != Some(&board) {
                    return;
                }
                if !here || flat_board(&th["viewer"]) != Some(board.1.as_str()) {
                    st.ahead = None; // left, or 3D is on show and asks for itself
                    return;
                }
                times("a scene is asked for ahead of 3D"); // i18n-ok: log
                // Its answer is for nobody: the hub keeps the scene, and 3D asks for it again.
                let tag = NEXT.fetch_add(1, Ordering::Relaxed);
                let ask = json!({"action":"scene","thread":board.0,"pcb":board.1,"force":false});
                if app.tx.try_send(Command::Ask("sexcrandr.pane".into(), ask, tag)).is_err() {
                    st.ahead = None;
                    return;
                }
                if st.child.is_none() && st.request == 0 && !st.cold && !st.still {
                    let home = st.home();
                    st.child = ChildPane::start(None, home.as_deref(), cx);
                    if st.child.is_some() {
                        st.local = true;
                        st.parked = Some(Instant::now());
                        app.studio_tick(cx);
                    }
                }
            });
        })
        .detach();
    }

    /// The card that draws was chosen anew, and Auto weighs the two again. SexyRendr takes its card as it starts: the one on show stays until another
    /// is ready (swap.rs), or it goes and the next look at the board starts another.
    pub(crate) fn studio_renderer_changed(&mut self, cx: &mut Context<Self>) {
        super::solid_gpu::renderer_changed();
        super::gpuuse::settle(None);
        times(&format!("the 3D renderer setting is now {}", RendererMode::current().name())); // i18n-ok: log
        self.local.studio_card.clear();
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.screens.studio.weighed.clear();
            if self.studio_other_card(cx) {
                return;
            }
        }
        super::gpuuse::studio_gone();
        self.screens.studio.clear(&self.tx);
        cx.notify();
    }

    fn studio_park(&mut self) {
        if self.screens.studio.parked.is_none() && !self.screens.studio.park(&self.tx) {
            self.studio_close();
        }
    }

    pub(crate) fn studio_view(
        &mut self,
        tile: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Pane {
        match self.studio_picture(tile, window, cx) {
            Some(picture) => Pane { choice: self.studio_choice(cx), picture },
            None => Pane::default(),
        }
    }

    /// The row over a board's 3D view, whoever draws it: which renderer, and what SexyRendr is doing with a way to stop it.
    fn studio_choice(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let light = self.light();
        let c = |n: &str| theme::color(light, n);
        let st = &self.screens.studio;
        let trouble = st.trouble();
        let drawing = st.on && !st.fallback;
        if !st.offered && !drawing && !trouble {
            return None;
        }
        let button = |cx: &mut Context<Self>, id: &'static str, label: String, active: bool| {
            div()
                .id(id)
                .when(crate::art::rects_on(), |d| {
                    d.relative().child(crate::art::probe_rect(format!("studio:{id}")))
                })
                .flex_none()
                .px_2()
                .py_1()
                .border_1()
                .border_color(c(if active { "accent" } else { "line" }))
                .text_color(c(if active { "accent" } else { "text" }))
                .cursor_pointer()
                .hover(|s| s.bg(c("raise")))
                .child(label)
                .on_click(cx.listener(move |app, _, _, cx| app.studio_action(id, cx)))
        };
        let pending = st.pending();
        let retry = !pending && (trouble || st.retry);
        let say = if trouble {
            [t("sexcrandr.failed"), st.why.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
        } else if pending || retry || st.missing {
            st.status.clone()
        } else {
            String::new()
        };
        let row = div()
            .id("studio-choice")
            .flex_none()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_1()
            .py_1()
            .text_size(crate::scale::tpx(12.))
            .child(button(cx, "regular", t("sexcrandr.regular"), !drawing))
            .child(button(cx, "open", BRAND.into(), drawing))
            .child(div().flex_1().min_w_0().px_1().truncate().text_color(c("dim")).child(say))
            .when(pending, |d| d.child(button(cx, "cancel", t("common.cancel"), false)))
            .when(retry, |d| d.child(button(cx, "retry", t("tools.retry"), false)));
        Some(row.into_any_element())
    }

    /// None: no board here. Some(None): the regular 3D view draws it, also while SexyRendr has nothing to show yet.
    fn studio_picture(
        &mut self,
        tile: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Option<AnyElement>> {
        // "CPU" asks for no graphics card at all, and SexyRendr is nothing without one: the light page draws.
        if RendererMode::current() == RendererMode::Cpu {
            return None;
        }
        let th = &self.data["thread"];
        let v = &th["viewer"];
        if tile.is_none()
            && v["open"] == "split"
            && !crate::screens::viewer::split_visible().contains(&"3d")
        {
            self.studio_park();
            return None;
        }
        let key = if let Some(id) = tile {
            pcb_key(self.screens.plots.tile_keys(id).first()?)?
        } else {
            board_key(v)?
        };
        let thread = attach::raw_id(th["id"].as_str()?);
        let target = self.screens.attacher.target.as_ref();
        let local = cfg!(any(target_os = "linux", windows, target_os = "macos"))
            && self.screens.offers.on_home.is_none()
            && target.is_some_and(|t| kicad_pane::local(Some(&t.addr), th))
            && kicad_pane::top_of(window).is_some();
        let chosen = self.local.board_3d == "sexyrendr"; // i18n-ok: stored setting
        let light = self.light();
        let c = |n: &str| theme::color(light, n);
        let film = self.screens.mgmt.film();
        let map = crate::screens::netmap::solid(&self.screens.mgmt);
        let live = crate::screens::mgmt_live::on(&self.screens.mgmt);
        let back = studio_back(&self.local.viewer_bg, self.local.viewer_bg_rgb, light);
        let probed = crate::screens::plotview::probed_part(self);
        let page: Option<Entity<SolidPage>> = tile
            .map_or_else(|| self.screens.active_solid(), |id| self.screens.tile_solid(id))
            .cloned();
        let connected = self.status == "Connected"; // i18n-ok: protocol status
        let st = &mut self.screens.studio;
        if st.parked.is_some() || st.key != key || st.thread != thread || st.local != local {
            // pressed while its board was not on the page: this is the page it was pressed for
            let asked = (st.thread.is_empty() && st.pressed).then_some((st.still, st.high, st.shot, st.force));
            let pressed = asked.is_some() || (st.parked.is_some() && st.pressed);
            let same = st.key == key && st.thread == thread;
            let resume = st.parked.is_some() && same;
            let width = st.width;
            let warm = if local && st.local {
                st.child.take()
            } else {
                None
            };
            #[cfg(any(windows, target_os = "macos"))]
            let other = warm.is_some().then(|| (st.next.take(), st.weigh.take()));
            st.clear(&self.tx);
            #[cfg(any(windows, target_os = "macos"))]
            {
                (st.next, st.weigh) = other.unwrap_or_default();
            }
            st.width = width;
            st.other = !same && warm.is_some();
            st.child = warm;
            st.thread = thread.into();
            st.key = key.into();
            st.local = local;
            st.pcb = key.splitn(3, '|').nth(2)?.into();
            (st.still, st.high, st.shot, st.force) = asked.unwrap_or_default();
            st.pressed = pressed;
            if pressed || (chosen && !st.stopped.contains(&st.here())) {
                st.start(&self.tx);
            } else {
                st.child = None;
                st.probe(&self.tx);
            }
            if resume && let Some(p) = st.child.as_ref() {
                let files = p.dependencies.clone();
                let request = st.request;
                cx.spawn(async move |weak, cx| {
                    if cx
                        .background_executor()
                        .spawn(async move { unchanged(&files) })
                        .await
                    {
                        let _ = weak.update(cx, |app, cx| {
                            let st = &mut app.screens.studio;
                            if st.request == request
                                && let Some(p) = &mut st.child
                            {
                                p.generation = request;
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
        }
        if connected && std::mem::take(&mut st.unasked) && !st.on {
            st.probe(&self.tx);
        }
        // The renderer makes itself ready while the hub prepares the scene.
        if st.on && st.local && !st.still && !st.fallback && !st.cold && st.request != 0 && st.child.is_none() {
            let home = st.home();
            st.child = ChildPane::start(None, home.as_deref(), cx);
        }
        st.covering = false;
        if st.page != page {
            st.page = page.clone();
        }
        // The light page opens as the renderer will, and stays where the person turns it.
        let look = page.as_ref().filter(|_| st.on && st.local && !st.still && !st.fallback).and_then(|page| {
            page.update(cx, |s, _| {
                s.as_studio();
                s.studio_look()
            })
        });
        let button = |cx: &mut Context<Self>, id: &'static str, label: String| {
            div()
                .id(id)
                .when(crate::art::rects_on(), |d| {
                    d.relative()
                        .child(crate::art::probe_rect(format!("studio:{id}")))
                })
                .max_w_full()
                .truncate()
                .px_2()
                .py_1()
                .cursor_pointer()
                .hover(|s| s.bg(c("raise")))
                .child(label)
                .on_click(cx.listener(move |app, _, _, cx| app.studio_action(id, cx)))
        };
        // Known before the tools are first drawn, so that all that fit are there at once.
        let weak = cx.entity().downgrade();
        let ruler = canvas(
            move |bounds, _, cx| {
                let w: f32 = bounds.size.width.into();
                cx.defer(move |cx| {
                    let _ = weak.update(cx, |app, cx| {
                        let st = &mut app.screens.studio;
                        if (st.width - w).abs() > 0.5 {
                            st.width = w;
                            cx.notify();
                        }
                    });
                });
            },
            |_, _, _, _| {},
        )
        .w_full()
        .h(px(0.));
        let mut panel = div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(ruler)
            .text_size(crate::scale::tpx(12.))
            .text_color(c("dim"));
        if st.fallback || !st.on {
            return Some(None);
        }
        let mut still = None;
        let was_loading = std::mem::take(&mut st.loading);
        if !st.blob.is_empty() {
            match self.screens.images.get(target, &st.blob) {
                images::Slot::Ready(image) => {
                    still = Some((image, st.blob.clone(), st.drawn.2));
                    st.before = None;
                    st.child = None;
                    if was_loading {
                        st.standins = std::mem::take(&mut st.coming);
                        st.status.clear();
                    }
                }
                images::Slot::Failed => {
                    // forgotten, or the same picture made again would fail without being fetched
                    self.screens.images.retry();
                    st.blob.clear();
                    st.broke(capture_label("error", &t("notify.failed")));
                    cx.notify();
                }
                _ => {
                    st.loading = true;
                    st.status = capture_label("download", &t("gpui.c.solidcraft.downloading"));
                }
            }
        }
        if film.is_some() && (st.still || !st.local) {
            return None; // a still picture cannot play it: the 3D page does
        }
        if let Some(page) = &page {
            page.update(cx, |s, _| s.film_on(FilmOn::Coming, false));
        }
        if let Some(p) = st.child.as_mut() {
            #[cfg(not(any(windows, target_os = "macos")))]
            if p.bind(window, cx).is_none() {
                st.fail();
                return Some(None);
            }
            if p.frame.is_none() {
                p.tick();
            }
            if p.back != back {
                let _ = p.commands.send(format!("background {back}\n")); // i18n-ok: renderer protocol
                p.back = back.clone();
            }
            p.aim(look);
            if !st.missing && p.ready() && p.board == st.key && (p.generation != 0 || st.request == 0) {
                if !st.still {
                    st.before = None;
                }
                #[cfg(not(any(windows, target_os = "macos")))]
                let (marker, place) = (p.marker.clone(), p.place.clone());
                #[cfg(not(any(windows, target_os = "macos")))]
                {
                    p.aiming = false; // its window is up
                }
                if p.lit != probed {
                    let _ = p.commands.send(format!("lit {}\n", probed.replace(['\n', '\r'], " "))); // i18n-ok: renderer protocol
                    p.lit = probed.clone();
                }
                let scheme = crate::mousecfg::solid();
                let config = json!({"drag":scheme.drags.map(|a| a.name()),"wheel":scheme.wheels.map(|a| a.name()),"invert":crate::mousecfg::invert(),"scale":crate::scale::s()}).to_string();
                if !cfg!(any(windows, target_os = "macos")) && config != p.bindings {
                    let _ = p.commands.send(format!("bindings {config}\n")); // i18n-ok: child IPC
                    p.bindings = config;
                }
                let badge = p
                    .notice
                    .as_ref()
                    .map(|(_, msg)| msg.clone())
                    .unwrap_or_else(|| badge(&p.status, &st.standins));
                let mut tools = vec![
                    ("fit", t("viewer.fit"), false),
                    ("inspector", t("sexcrandr.studio"), p.inspector),
                ];
                for &shot in &SHOTS[..7] {
                    tools.push((shot, shot_label(shot), p.view == shot));
                }
                tools.extend([
                    ("ortho", t("viewer.c.proj.ortho"), p.ortho),
                    ("refresh", trs("Refresh"), st.request != 0),
                ]);
                let lengths = tools
                    .iter()
                    .map(|(_, s, _)| s.chars().count())
                    .collect::<Vec<_>>();
                let n = camera_count(&lengths, st.width, crate::scale::s());
                // Reserve Studio early when measuring, then group visible camera tools.
                if n > 2 {
                    let studio = tools.remove(1);
                    tools.insert((n - 1).min(9), studio);
                }
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .py_1()
                    .overflow_hidden();
                let mut extra = div().flex().flex_wrap().gap_1().px_1().pb_1();
                for (idx, (id, label, active)) in tools.into_iter().enumerate() {
                    let tool = button(cx, id, label)
                        .flex_none()
                        .border_1()
                        .border_color(c(if active { "accent" } else { "line" }))
                        .text_color(c(if active { "accent" } else { "text" }));
                    if idx < n {
                        row = row.child(tool)
                    } else {
                        extra = extra.child(tool)
                    }
                }
                if n < lengths.len() {
                    row = row.child(
                        button(cx, "more", "…".into())
                            .px_1()
                            .flex_none()
                            .border_1()
                            .border_color(c(if st.more { "accent" } else { "line" })),
                    );
                }
                row = row.child(div().flex_1().min_w_0());
                for (id, icon, label) in [
                    ("movie", "video", t("sexcrandr.movie.save")),
                    ("export", "download", format!("{} {PNG}", t("common.save"))), // i18n-ok: localized action and PNG format
                    ("copy", "copy", format!("{} {PNG}", t("common.copy"))), // i18n-ok: localized action and PNG format
                ] {
                    row = row.child(
                        div()
                            .id(id)
                            .when(crate::art::rects_on(), |d| {
                                d.relative()
                                    .child(crate::art::probe_rect(format!("studio:{id}")))
                            })
                            .flex_none()
                            .p_1()
                            .cursor_pointer()
                            .border_1()
                            .border_color(c("line"))
                            .hover(|s| s.bg(c("raise")))
                            .tooltip(crate::keys::tip_raw(&label, "", light))
                            .child(crate::art::icon(icon, 16. * crate::scale::s(), c("text")))
                            .on_click(cx.listener(move |app, _, _, cx| app.studio_action(id, cx))),
                    );
                }
                #[cfg(any(windows, target_os = "macos"))]
                let mut viewport = p.surface(cx);
                #[cfg(not(any(windows, target_os = "macos")))]
                let mut viewport = div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        canvas(
                            move |b, w, _| {
                                *place.lock().unwrap() = Some(b);
                                *marker.lock().unwrap() =
                                    Some(w.insert_hitbox(b, HitboxBehavior::Normal).id);
                            },
                            |_, _, _, _| {},
                        )
                        .size_full(),
                    );
                // Beside the picture where there is room for both, else over it.
                #[cfg(any(windows, target_os = "macos"))]
                let mut beside = None;
                #[cfg(any(windows, target_os = "macos"))]
                if p.inspector {
                    let room = st.width >= 600.;
                    let mut controls = div()
                        .id("studio-options")
                        .flex_none()
                        .when(room, |d| d.h_full().border_l_1().border_color(c("line")))
                        .when(!room, |d| d.absolute().right_0().bottom(px(34.)).top_0())
                        .overflow_y_scroll()
                        .bg(c("raise"))
                        .occlude()
                        .flex()
                        .flex_col()
                        .p_2()
                        .gap_1();
                    for options in [
                        [
                            ("realtime", "sexcrandr.realtime", p.stream.realtime),
                            ("trace", "sexcrandr.trace", !p.stream.realtime),
                        ],
                        [
                            ("dark", "settings.theme.dark", back == "0"),
                            ("light", "settings.theme.light", back == "1"),
                        ],
                        [
                            ("mat", "sexcrandr.mat", p.stream.mat),
                            ("dof", "sexcrandr.dof", p.stream.dof),
                        ],
                    ] {
                        let mut choices = div().flex().gap_1();
                        for (id, key, active) in options {
                            choices = choices.child(
                                button(cx, id, t(key)).when(active, |d| d.text_color(c("accent"))),
                            );
                        }
                        controls = controls.child(choices);
                    }
                    for (key, value, minus, plus) in [
                        ("sexcrandr.exposure", p.stream.exposure, "ev-", "ev+"),
                        ("sexcrandr.aperture", p.stream.aperture, "f-", "f+"),
                    ] {
                        controls = controls.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(t(key))
                                .child(div().flex_1())
                                .child(button(cx, minus, "−".into()))
                                .child(format!("{:.1}", value as f32 / 10.))
                                .child(button(cx, plus, "+".into())),
                        );
                    }
                    controls = controls.child(stream::dials(&p.stream.dials, light, cx));
                    if room {
                        beside = Some(controls);
                    } else {
                        viewport = viewport.child(controls);
                    }
                }
                if let Some(part) = st.parts.get(&probed) {
                    let row = |name: String, value: String| {
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_none().text_color(c("dim")).child(name))
                            .child(div().min_w_0().whitespace_normal().child(value))
                    };
                    let model = if part.simple { t("sexcrandr.part.simple") } else { part.model.clone() };
                    viewport = viewport.child(
                        div()
                            .id("studio-part")
                            .when(crate::art::rects_on(), |d| d.child(crate::art::probe_rect("studio:part".into())))
                            .occlude()
                            .absolute()
                            .top_1()
                            .left_1()
                            .max_w(relative(0.6))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .px_2()
                            .py_1()
                            .bg(c("raise"))
                            .border_1()
                            .border_color(c("line"))
                            .text_color(c("text"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(crate::scale::tpx(14.))
                                    .child(div().flex_none().text_color(c("accent")).child(probed.clone()))
                                    .child(div().flex_1().min_w_0().truncate().child(part.value.clone()))
                                    .child(
                                        div()
                                            .id("studio-part-close")
                                            .flex_none()
                                            .px_1()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(c("line")))
                                            .child("×")
                                            .on_click(cx.listener(|app, _, _, cx| {
                                                crate::screens::plotview::probe_part(app, "");
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .when(!model.is_empty(), |d| d.child(row(t("sexcrandr.part.model"), model)))
                            .children(crate::screens::mgmt_power::of_part(&self.screens.mgmt, &probed).into_iter().map(|(name, value, bad)| row(name, value).when(bad, |d| d.text_color(c("bad")))))
                            .when(!part.footprint.is_empty(), |d| {
                                d.child(row(t("sexcrandr.part.footprint"), part.footprint.clone()))
                            }),
                    );
                }
                if !badge.is_empty() {
                    viewport = viewport.child(
                        div()
                            .id("studio-status")
                            .occlude()
                            .absolute()
                            .when(p.inspector && st.width < 540., |d| d.bottom(relative(0.47)))
                            .when(!(p.inspector && st.width < 540.), |d| d.bottom_1())
                            .max_w_full()
                            .truncate()
                            .left_1()
                            .bg(c("raise"))
                            .text_color(c("text"))
                            .px_2()
                            .py_1()
                            .child(badge),
                    );
                }
                if st.more && n < lengths.len() {
                    viewport = viewport.child(
                        extra
                            .id("studio-overflow")
                            .occlude()
                            .absolute()
                            .right_0()
                            .top_0()
                            .max_w_full()
                            .max_h_full()
                            .overflow_y_scroll()
                            .pt_1()
                            .bg(c("raise"))
                            .border_1()
                            .border_color(c("line"))
                            .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                                app.screens.studio.more = false;
                                cx.notify();
                            })),
                    );
                }
                let anew = p.show_over(film.as_ref(), map.as_ref(), live);
                if let Some(page) = &page {
                    let tell = FilmOn::There(p.commands.clone());
                    page.update(cx, |s, _| s.film_on(tell, anew));
                    if !st.film_bar.as_ref().is_some_and(|b| b.read(cx).is_of(page)) {
                        st.film_bar = Some(cx.new(|cx| FilmBar::new(page, cx)));
                    }
                }
                let film_bar = st.film_bar.clone().filter(|_| film.is_some() && map.is_none() && page.is_some());
                let map_bar = map.as_ref().map(|m| crate::screens::netmap::bar(m, light));
                let movie_row = p.movie.as_ref().map(|m| {
                    let stop = button(cx, "movie-stop", t("sexcrandr.movie.stop"));
                    m.row(light, stop.flex_none().border_1().border_color(c("line")))
                });
                // The renderer's picture comes in over what was there, the light page's of the same view when it had one. The clock runs from
                // when it is on the screen, not from when it came: a window busy with the light page would eat the fade up.
                #[cfg(any(windows, target_os = "macos"))]
                let viewport = {
                    if std::mem::take(&mut p.fresh) {
                        p.arrived = Some(Instant::now());
                    }
                    let way = faded(p.arrived.map(|at| at.elapsed()));
                    let under = page.clone().filter(|page| way < 1.0 && page.read(cx).shown_key() == key);
                    st.covering = under.is_some();
                    let way = if st.covering { way } else { 1.0 };
                    if st.covering {
                        window.request_animation_frame();
                    }
                    let own = div().absolute().top_0().left_0().h_full().flex().flex_col().child(viewport);
                    let view = div()
                        .relative()
                        .w_full()
                        .flex_1()
                        .min_h_0()
                        .children(under.map(|page| div().absolute().size_full().child(page)))
                        .child(own.w_full().occlude().opacity(way));
                    div().flex().w_full().flex_1().min_h_0().child(view.h_full().w_auto().min_w_0()).children(beside)
                };
                self.studio_tick(cx);
                return Some(Some(
                    panel
                        .child(row)
                        .child(viewport)
                        .children(movie_row)
                        .children(film_bar)
                        .children(map_bar)
                        .children(crate::screens::mgmt_power::steps_bar(&self.screens.mgmt, light, cx))
                        .children(crate::screens::mgmt_live::bar(&self.screens.mgmt, light, cx))
                        .into_any_element(),
                ));
            }
        }
        if still.is_none()
            && let Some((blob, (_, _, shot))) = &st.before
            && let images::Slot::Ready(image) = self.screens.images.get(target, blob)
        {
            still = Some((image, blob.clone(), *shot));
        }
        let Some((image, blob, shot)) = still.filter(|_| !st.missing) else {
            self.studio_tick(cx);
            return Some(None);
        };
        let mut bar = div().flex().items_center().flex_wrap().gap_1();
        if st.local {
            bar = bar.child(button(cx, "open", trs("3D")));
        }
        for &name in SHOTS {
            bar = bar.child(
                button(cx, name, shot_label(name))
                    .when(name == SHOTS[st.shot], |b| b.text_color(c("accent"))),
            );
        }
        bar = bar.child(button(cx, "refresh", trs("Refresh")));
        let save = images::Save {
            img: image.clone(),
            name: format!("{}.png", SHOTS[shot]),
            src: target.cloned().map(|t| (t, blob.clone())),
            shrunk: self.screens.images.shrunk(&blob).is_some(),
            sent: false,
        };
        let copy = save.clone();
        let key = format!("studio-{blob}");
        let label = media_copy::label(&self.screens.media_copy, &key);
        bar = bar
            .child(
                div()
                    .id("studio-save")
                    .max_w_full()
                    .truncate()
                    .px_2()
                    .cursor_pointer()
                    .child(format!("{} {}", t("common.save"), PNG))
                    .on_click(cx.listener(move |app, _, _, cx| app.save_image(save.clone(), cx))),
            )
            .child(
                div()
                    .id("studio-copy")
                    .max_w_full()
                    .truncate()
                    .tooltip(crate::keys::tip_raw(&t("image.copy"), "", light))
                    .px_2()
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (save, key) = (copy.clone(), key.clone());
                        let images = this.screens.images.clone();
                        cx.spawn(async move |weak, cx| {
                            let original = cx
                                .background_executor()
                                .spawn(async move { images.original(&save) })
                                .await;
                            let _ = weak.update(cx, |app, cx| {
                                let ok = original
                                    .is_ok_and(|img| copy_render(&img, |image| cx.try_write_image(image)));
                                app.media_feedback(key, ok, cx);
                            });
                        })
                        .detach();
                    })),
            );
        let standins = st.standins.clone();
        self.studio_tick(cx);
        Some(Some(
            panel
                .child(bar)
                .child(img(image).flex_1().min_h_0().w_full().object_fit(ObjectFit::Contain))
                .when(!standins.is_empty(), |d| {
                    d.child(div().w_full().px_2().py_1().truncate().child(standins))
                })
                .into_any_element(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, Instant, Studio, board_key, unchanged, why_not};
    use serde_json::json;
    #[test]
    fn a_raw_picture_is_drawn_byte_for_byte_and_a_jpeg_still_decodes() {
        use super::picture;
        use std::io::{Cursor, Read};
        let pixels: Vec<u8> = (0..3 * 2 * 4).map(|i| i as u8 * 9).collect();
        let head = "raw 24 3 2 0 1 custom";
        assert!(picture::header(head) && picture::header("frame 9 3 2 0 0 hero") && !picture::header("loaded"));
        // the next line is left where it is
        let mut pipe = Cursor::new([pixels.clone(), b"loaded\n".to_vec()].concat());
        let bytes = picture::read(head, &mut pipe).unwrap();
        let at = bytes.as_ptr();
        let image = picture::decode(head, bytes).unwrap();
        assert_eq!((image.size(0).width.0, image.size(0).height.0), (3, 2));
        assert_eq!(image.as_bytes(0), Some(&pixels[..]));
        assert_eq!(image.as_bytes(0).unwrap().as_ptr(), at, "copied");
        let mut rest = String::new();
        pipe.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "loaded\n");
        // cut short, of another size than it says, none, too many
        assert!(picture::read(head, &mut Cursor::new(vec![0; 23])).is_none());
        for bad in ["raw 24 3 3 0 1 custom", "raw 0 0 0 0 0 hero", "raw 16777220 2 2097152 0 0 hero", "raw 24", "raw x 3 2 0 0 hero"] {
            assert!(picture::read(bad, &mut Cursor::new(vec![0; 64])).is_none(), "{bad}");
        }
        // an older renderer answers with JPEG
        let mut jpeg = Vec::new();
        ::image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode(&[200; 27], 3, 3, ::image::ExtendedColorType::Rgb8).unwrap();
        let head = format!("frame {} 3 3 0 0 hero", jpeg.len());
        let bytes = picture::read(&head, &mut Cursor::new(jpeg)).unwrap();
        let image = picture::decode(&head, bytes).unwrap();
        assert_eq!(image.size(0).width.0, 3);
        assert!(image.as_bytes(0).unwrap().chunks(4).all(|p| p[3] == 255 && p[0].abs_diff(200) < 3));
    }
    #[test]
    fn a_part_says_its_value_model_and_footprint() {
        let parts = super::parts_of(&json!({
            "components":[
                {"ref":"C1","value":"100nF","model":"C_0805.step","footprint":"Capacitor_SMD:C_0805"},
                {"ref":"J1","value":"Conn","model":"","footprint":"Lib:Odd"}],
            "fallback_models":{"generated_refs":["J1"]}}));
        assert_eq!((parts["C1"].value.as_str(), parts["C1"].model.as_str(), parts["C1"].simple), ("100nF", "C_0805.step", false));
        assert!(parts["J1"].simple && parts["J1"].footprint == "Lib:Odd");
        assert!(super::parts_of(&json!(null)).is_empty());
    }
    #[test]
    fn the_first_picture_fades_in_once() {
        use std::time::Duration;
        let at = |ms| super::faded(Some(Duration::from_millis(ms)));
        assert_eq!(at(0), 0.0);
        assert!((1..=14).all(|i| at(i * 50) > at(i * 50 - 50)));
        assert_eq!((at(700), at(9000), super::faded(None)), (1.0, 1.0, 1.0));
    }
    #[test]
    fn the_wait_for_a_scene_only_goes_forward() {
        let steps: Vec<f32> = (0..=5).map(|s| super::making(Some(s), false).1).chain([super::making(None, true).1]).collect();
        assert!(steps.windows(2).all(|w| w[0] < w[1]) && steps[6] < 1.0, "{steps:?}");
        assert!(super::making(Some(3), false).0.ends_with("3/6"));
        assert_eq!(super::making(None, false), super::making(Some(0), false));
    }
    #[test]
    fn parts_without_a_model_are_counted_and_named() {
        assert_eq!(super::standins(&json!(null)), "");
        assert_eq!(super::standins(&json!({"count":2,"refs":["C4","R1"]})), "No 3D model, drawn as simple shapes (2): C4, R1");
        let note = "No 3D model, drawn as simple shapes (1): C4";
        assert_eq!(super::badge("32 spp · OIDN", note), format!("32 spp · OIDN · {note}"));
        assert_eq!((super::badge("", note), super::badge("32 spp · OIDN", "")), (note.into(), "32 spp · OIDN".into()));
        assert_eq!(super::standins(&json!({"count":1,"refs":["C4"],"library":true})), "KiCad's 3D model library was not found, drawn as simple shapes (1): C4");
        assert!(super::standins(&json!({"count":14,"refs":["C4"]})).ends_with("(14): C4…"));
    }
    #[test]
    fn studio_copy_offers_only_the_exported_png_and_reports_rejection() {
        use gpui::{Image, ImageFormat};
        let bytes = include_bytes!("../../../../assets/icon/backplane-64.png").to_vec();
        let image = Image::from_bytes(ImageFormat::Png, bytes.clone());
        assert!(super::copy_render(&image, |img| {
            assert_eq!(img.bytes, bytes);
            #[cfg(target_os = "linux")]
            assert_eq!(
                gpui::linux_clipboard_offers(&gpui::ClipboardItem::new_image(img)),
                vec![("image/png", bytes)]
            );
            true
        }));
        assert!(!super::copy_render(&image, |_| false));
        let bad = Image::from_bytes(ImageFormat::Png, Vec::new());
        assert!(!super::copy_render(&bad, |_| panic!("empty render")));
    }

    #[test]
    fn studio_reserves_both_file_actions_before_camera_tools() {
        for scale in [0.8, 1., 1.25, 1.6] {
            for width in [150., 240., 320., 480., 960., 1600.] {
                let lengths = [3, 6, 3, 3, 6, 5, 5, 4, 4, 5, 7];
                let n = super::camera_count(&lengths, width, scale);
                let remaining = width
                    - lengths[..n]
                        .iter()
                        .map(|&len| 24. + len as f32 * 12. * scale)
                        .sum::<f32>();
                assert!(remaining >= 16. + 3. * (16. * scale + 14.) - 0.01);
            }
        }
    }

    #[test]
    fn only_validated_files_can_resume_a_parked_view() {
        assert!(!unchanged(&[]));
        let exe = std::env::current_exe().unwrap();
        assert!(!unchanged(&[(exe.clone(), None)]));
        assert!(!unchanged(&[(exe, Some((0, 0, 0, 0, 0)))]));
    }

    #[test]
    fn a_board_of_a_newer_kicad_is_said_so() {
        let why = why_not(&serde_json::json!({"ok": false, "why": {"why": "newer", "board": "10.99", "kicad": "10.0.8"}}));
        assert!(why.contains("10.99") && why.contains("10.0.8"), "{why}");
        assert!(why_not(&serde_json::json!({"ok": false, "error": "x", "why": null})).is_empty());
        assert_eq!(why, why_not(&serde_json::json!({"ok": true, "result": {"phase": "failed", "why": {"why": "newer", "board": "10.99", "kicad": "10.0.8"}}})));
    }

    #[test]
    fn revision_watch_reloads_once_and_recovers_after_delete() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(5);
        let mut st = Studio {
            local: true,
            revision: Some("before".into()),
            ..Default::default()
        };
        st.watch(&tx);
        assert!(matches!(rx.try_recv(),Ok(Command::Ask(_,p,_)) if p["revision"]=="before"));
        assert!(!st.watch_answer(&tx, "current"));
        assert!(rx.try_recv().is_err());
        assert!(st.watch_answer(&tx, "board"));
        assert!(st.missing);
        assert!(st.watch_answer(&tx, "changed"));
        assert!(
            matches!(rx.try_recv(),Ok(Command::Ask(_,p,_)) if p["action"]=="scene" && p["force"]==false)
        );
        st.checked = None;
        st.watch(&tx);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn split_uses_board_model_and_never_a_schematic_or_step() {
        let mut v = json!({"open":"split","panes":[{"key":"1|root|project.kicad_sch"},{"key":"0|root|a.kicad_pcb"},{"key":"2|root|a.kicad_pcb"}]});
        assert_eq!(board_key(&v), Some("2|root|a.kicad_pcb"));
        v["panes"][2]["key"] = json!("2|root|bracket.step");
        assert_eq!(board_key(&v), None);
        assert!(board_key(&json!({"open":"mech","key":"2|root|"})).is_none());
        assert!(board_key(&json!({"open":"3d","key":"2|root|"})).is_some());
    }

    #[test]
    fn the_background_setting_is_the_renderers_too() {
        for (mode, light, says) in [("auto", true, "1"), ("auto", false, "0"), ("light", false, "1"), ("dark", true, "0"), ("custom", false, "00a9c7")] {
            assert_eq!(super::studio_back(mode, 0xa9c7, light), says);
        }
    }

    #[test]
    fn a_right_click_offers_what_can_be_done_there() {
        let does = |name, part, views: &[&str]| -> Vec<String> {
            super::menu_items(name, part, "a.kicad_pcb", views, "light", Some("zoom 2.5 0 0")).into_iter().map(|i| i.value).collect()
        };
        let part = super::Part { value: "74HC14".into(), ..Default::default() };
        let on = does("U1", Some(&part), &["board", "schematic"]);
        assert_eq!(on[..3], ["view:board", "view:schematic", "zoom 2.5 0 0"]);
        assert!(on[3].contains("U1") && on[3].contains("74HC14") && on[3].contains("a.kicad_pcb"));
        assert_eq!(on[5..], ["fit", "light", "dark", "auto", "backdrop"]);
        assert!(!does("U1", None, &["board"]).contains(&"view:schematic".to_string()));
        assert_eq!(does("", None, &["board", "schematic"]), ["fit", "light", "dark", "auto", "backdrop"]);
        let ticked: Vec<_> = super::menu_items("", None, "", &[], "light", None).into_iter().filter(|i| i.label.starts_with('✓')).map(|i| i.value).collect();
        assert_eq!(ticked, ["light"]);
    }

    #[test]
    fn a_board_in_2d_is_made_ready_for_3d() {
        let key = "0|root|a.kicad_pcb";
        assert_eq!(super::flat_board(&json!({"open":"board","key":key})), Some("a.kicad_pcb"));
        // the project's own board: the hub finds it
        for v in [json!({"open":"board","key":"0|root|"}), json!({"open":"schematic","key":"1|root|a.kicad_sch"})] {
            assert_eq!(super::flat_board(&v), Some(""));
        }
        let tile = |kind: &str| json!({"kind":kind,"key":key});
        assert_eq!(super::flat_board(&json!({"tiled":true,"tiles":{"t1":tile("board")}})), Some("a.kicad_pcb"));
        for v in [json!({"open":"3d","key":key}), json!({"open":"mech"}), json!({}), json!({"tiled":true,"tiles":{"t1":tile("board"),"t2":tile("3d")}}), json!({"tiled":true,"tiles":{"t1":tile("files")}})] {
            assert_eq!(super::flat_board(&v), None, "{v}");
        }
    }

    #[test]
    fn a_renderer_that_is_not_installed_is_no_failure_until_it_is_asked_for() {
        let mut st = Studio::default();
        assert!(!st.trouble());
        st.fail();
        assert!(st.trouble(), "one that is there and did not start");
        st.absent = true;
        assert!(!st.trouble(), "none to start");
        st.pressed = true;
        assert!(st.trouble(), "the person pressed for it");
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        st.start(&tx);
        assert!(!st.trouble() && !st.absent, "a new start asks again");
    }

    fn asked(rx: &mut tokio::sync::mpsc::Receiver<Command>) -> Vec<(String, String)> {
        let mut all = vec![];
        while let Ok(Command::Ask(_, p, _)) = rx.try_recv() {
            all.push((p["action"].as_str().unwrap().into(), p["job"].as_str().unwrap_or("").into()));
        }
        all
    }

    #[test]
    fn a_first_render_that_is_cancelled_leaves_the_regular_view_and_does_not_come_back() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut st = Studio { thread: "t".into(), key: "2|root|a.kicad_pcb".into(), offered: true, ..Default::default() };
        st.probe(&tx);
        assert!(!st.on && !st.pending() && st.probing != 0);
        let Ok(Command::Ask(_, p, _)) = rx.try_recv() else { panic!() };
        assert_eq!((p["action"].as_str(), p["quick"].as_bool()), (Some("status"), Some(true)), "asks, starts nothing");
        st.start(&tx);
        assert!(st.on && st.pending());
        (st.request, st.job) = (0, "j1".into());
        assert!(st.pending());
        st.cancel(&tx);
        assert_eq!(asked(&mut rx), [("status".into(), "".into()), ("cancel".into(), "j1".into())]);
        assert!(!st.on && !st.pending() && !st.fallback && st.status.is_empty());
        assert!(st.stopped.contains(&st.here()));
        st.clear(&tx);
        // the first thing asked of the hub: whether it has a renderer is still to be learned, or the choice would go
        let mut new = Studio { thread: "n".into(), local: true, ..Default::default() };
        new.start(&tx);
        new.cancel(&tx);
        assert!(!new.on && new.probing != 0);
        asked(&mut rx);
        // another board's render does not forget it
        (st.thread, st.key) = ("t".into(), "2|root|b.kicad_pcb".into());
        st.start(&tx);
        st.clear(&tx);
        (st.thread, st.key) = ("t".into(), "2|root|a.kicad_pcb".into());
        assert!(st.offered && st.stopped.contains(&st.here()), "known when the person comes back");
        st.start(&tx);
        assert!(st.stopped.is_empty(), "asked for again");
        // a scene in preparation has no job: the hub is told all the same, and its late answer changes nothing
        asked(&mut rx);
        st.local = true;
        st.start(&tx);
        let scene = st.request;
        st.cancel(&tx);
        assert_eq!(asked(&mut rx), [("scene".into(), "".into()), ("cancel".into(), "".into())]);
        assert!(st.retire_stale(&tx, scene, &json!({"result":{"phase":"scene"}})));
        // so is one that another render or another board takes the place of
        st.start(&tx);
        st.still = true;
        st.start(&tx);
        assert_eq!(asked(&mut rx).iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["scene", "cancel", "status"]);
        st.still = false;
        st.start(&tx);
        st.clear(&tx);
        assert_eq!(asked(&mut rx).iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["scene", "cancel"]);
    }

    #[test]
    fn a_render_that_broke_keeps_the_picture_and_retry_asks_for_the_same_again() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut st = Studio { thread: "t".into(), on: true, blob: "/blob/a".into(), revision: Some("r1".into()), ..Default::default() };
        (st.shot, st.still, st.high) = (3, true, true);
        st.start(&tx);
        st.probe(&tx);
        assert!(st.pending() && !st.retry);
        st.lost();
        assert_eq!((st.blob.as_str(), st.shot, st.request, st.probing), ("/blob/a", 0, 0, 0));
        assert!(!st.pending() && st.retry && !st.status.is_empty() && st.unasked);
        assert_eq!(st.again, Some(((true, true, 3), false)));
        assert_eq!((st.still, st.high), (false, false), "as the picture on show");
        asked(&mut rx);
        st.start(&tx);
        assert!(!st.retry && st.again.is_none());
        st.cancel(&tx);
        assert!(!st.retry && st.again.is_none(), "a cancel is no failure");
        // a still on show stays one when the live view it was left for is cancelled
        st.drawn = (true, true, 3);
        (st.local, st.still, st.high, st.shot, st.force) = (true, false, false, 0, true);
        st.start(&tx);
        assert!(st.forced && !st.force && st.pending());
        st.cancel(&tx);
        assert_eq!((st.blob.as_str(), st.still, st.high, st.shot), ("/blob/a", true, true, 3));
        // with nothing under way the picture is not touched
        st.lost();
        assert!(!st.retry && st.blob == "/blob/a");
    }

    #[test]
    fn only_a_renderer_that_never_spoke_is_shown_unasked() {
        let long = Instant::now().checked_sub(super::MUTE * 2);
        assert!(super::mute(long, false));
        assert!(!super::mute(long, true), "a slow one says when it has drawn");
        assert!(!super::mute(Some(Instant::now()), false) && !super::mute(None, false), "counted from its window on, not from its start");
    }

    #[test]
    fn a_picture_stays_until_the_next_one_and_a_cancelled_save_is_not_rendered_again() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut st = Studio { thread: "t".into(), on: true, offered: true, blob: "/blob/a".into(), revision: Some("r1".into()), ..Default::default() };
        // another camera
        st.shot = 3;
        st.start(&tx);
        assert_eq!(st.before, Some(("/blob/a".into(), (false, false, 0))));
        st.start(&tx);
        assert_eq!(st.before, Some(("/blob/a".into(), (false, false, 0))), "a second press keeps it too");
        st.cancel(&tx);
        assert_eq!((st.blob.as_str(), st.shot, st.on), ("/blob/a", 0, true));
        // a picture on its way was never on show: the one before it stays the one to go back to
        st.shot = 3;
        st.start(&tx);
        (st.blob, st.drawn, st.loading) = ("/blob/b".into(), (false, false, 3), true);
        st.shot = 4;
        st.start(&tx);
        assert_eq!(st.before, Some(("/blob/a".into(), (false, false, 0))));
        st.cancel(&tx);
        assert_eq!((st.blob.as_str(), st.shot), ("/blob/a", 0));
        // a save of the board
        st.pending_revision = Some("r2".into());
        assert!(st.watch_answer(&tx, "changed"));
        st.cancel(&tx);
        assert_eq!((st.blob.as_str(), st.revision.as_deref(), st.ended), ("/blob/a", Some("r2"), 0), "the picture before is no render to end");
        asked(&mut rx);
        st.checked = None;
        st.watch(&tx);
        assert_eq!(asked(&mut rx), [("revision".into(), "".into())]);
        // the hub had prepared that save when the capture was cancelled: its answer says which one it is now
        st.job = "j".into();
        st.cancel(&tx);
        let ended = st.ended;
        st.saw(ended + 1000, &json!({"result":{"revision":"other"}}));
        st.checked = None;
        st.watch(&tx);
        assert_eq!((st.revision.as_deref(), asked(&mut rx)), (Some("r2"), vec![("cancel".into(), "j".into())]), "no check before the answer");
        st.saw(ended, &json!({"result":{"phase":"cancelled","revision":"r3"}}));
        assert_eq!((st.revision.as_deref(), st.ended), (Some("r3"), 0));
        // a check that went out while that answer was late asked about the save before: its answer is nobody's
        (st.ended, st.checking) = (ended, ended + 1);
        st.saw(ended, &json!({"result":{"phase":"cancelled","revision":"r4"}}));
        assert_eq!((st.revision.as_deref(), st.checking), (Some("r4"), 0));
        // the regular view, chosen
        st.regular(&tx);
        assert!(!st.on && st.blob.is_empty() && st.before.is_none() && !st.tick(&tx));
        st.checked = None;
        st.watch(&tx);
        assert!(asked(&mut rx).is_empty(), "nothing is watched for it");
    }

    #[test]
    fn late_start_is_cancelled_for_the_original_thread() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut studio = Studio {
            thread: "old".into(),
            ..Default::default()
        };
        studio.ask(&tx, "start");
        let Command::Ask(_, _, first) = rx.try_recv().unwrap() else {
            panic!()
        };
        studio.clear(&tx);
        studio.thread = "new".into();
        studio.ask(&tx, "start");
        let Command::Ask(_, _, second) = rx.try_recv().unwrap() else {
            panic!()
        };
        let reply = json!({"result":{"job":"abandoned"}});
        assert!(studio.retire_stale(&tx, first, &reply));
        let Command::Ask(_, args, _) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(args["action"], "cancel");
        assert_eq!(args["thread"], "old");
        assert_eq!(args["job"], "abandoned");
        assert_eq!(studio.request, second);
        assert!(!studio.retire_stale(&tx, second, &reply));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn remote_and_explicit_png_only_request_captures() {
        for (local, still, action) in [
            (true, false, "scene"),
            (true, true, "status"),
            (false, false, "status"),
            (false, true, "status"),
        ] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(5);
            let mut studio = Studio {
                local,
                still,
                thread: "test".into(),
                ..Default::default()
            };
            studio.start(&tx);
            let Command::Ask(m, p, tag) = rx.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(m, "sexcrandr.pane");
            assert_eq!(p["action"], action);
            assert_eq!(tag, studio.request);
            studio.job = "job".into();
            studio.clear(&tx);
            let Command::Ask(_, p, _) = rx.try_recv().unwrap() else {
                panic!()
            };
            assert_eq!(p["action"], "cancel");
            assert_ne!(tag, studio.request);
        }
    }
}
