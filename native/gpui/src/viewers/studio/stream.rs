//! Composite local renderer frames directly in GPUI on Windows and macOS.
//! This keeps input, clipping and layout in the same window as the editor.
use super::*;
use crate::{
    mouse::{Action, Scroll},
    mousecfg,
};

pub(super) const SAVE: u8 = 1;
pub(super) const COPY: u8 = 2;
/// How far, in pixels, a click may wander.
const CLICK: f32 = 4.;
/// How long a view is at rest before its card may be asleep.
const WAKE: Duration = Duration::from_secs(2);

/// `Asked`: where the press went down, and whether it has been let go before the answer came.
#[derive(Clone, Copy, Default)]
pub(super) enum Hold {
    #[default]
    No,
    Asked(Point<Pixels>, bool),
    On(Point<Pixels>),
}
#[derive(Default)]
pub(super) struct Stream {
    pub image: Option<Arc<RenderImage>>,
    pub(super) bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    /// The size it was told, in the screen's own pixels.
    pub(super) sized: Arc<Mutex<Option<(f32, f32)>>>,
    pub(super) drag: Option<(Action, Point<Pixels>)>,
    /// Where the button that selects, or the one that asks for a menu (true), went down, until it moves away from there: let go before
    /// that, it is a click.
    pub(super) press: Option<(Point<Pixels>, bool)>,
    /// A press on a circuit that is worked by hand (mgmt_live.rs): asked whose part it is on, or holding it.
    pub(super) hold: Hold,
    pub png: Option<PathBuf>,
    pub export: Arc<std::sync::atomic::AtomicU8>,
    pub dof: bool,
    pub mat: bool,
    pub realtime: bool,
    pub exposure: i32,
    pub aperture: i32,
    pub dials: super::dials::Dials,
    /// When the renderer was last told that the pointer is over its view.
    pub(super) woke: Option<Instant>,
}

impl Stream {
    /// The renderer has said whose part a press is on (`down REF`, or `down` for none). True: it has been let go already.
    pub(super) fn took(&mut self, said: &str) -> bool {
        let Hold::Asked(at, gone) = self.hold else {
            return false;
        };
        let on = said.starts_with("down ");
        self.hold = if on && !gone { Hold::On(at) } else { Hold::No };
        if on {
            // the part is worked, and the view stays as it is
            self.drag = None;
            self.press = None;
        }
        on && gone
    }
}

impl ChildPane {
    pub(super) fn stream_action(&mut self, action: &str) {
        let cmd = match action {
            "export" | "copy" => {
                let Some(name) = self
                    .stream
                    .png
                    .as_deref()
                    .and_then(Path::to_str)
                    .filter(|v| !v.contains(['\n', '\r']))
                else {
                    return;
                };
                let action = if action == "copy" { COPY } else { SAVE };
                if self
                    .stream
                    .export
                    .compare_exchange(0, action, Ordering::Relaxed, Ordering::Relaxed)
                    .is_err()
                {
                    return;
                }
                format!("png {name}") // i18n-ok: renderer protocol
            }
            "ortho" => format!("set ortho {}", u8::from(!self.ortho)), // i18n-ok: renderer protocol
            "inspector" => {
                self.inspector = !self.inspector;
                return;
            }
            "realtime" | "trace" => {
                self.stream.realtime = action == "realtime";
                format!("set realtime {}", u8::from(self.stream.realtime)) // i18n-ok: renderer protocol
            }
            "mat" => {
                self.stream.mat = !self.stream.mat;
                format!("set mat {}", u8::from(self.stream.mat)) // i18n-ok: renderer protocol
            }
            "ev-" | "ev+" => {
                self.stream.exposure =
                    (self.stream.exposure + if action == "ev+" { 1 } else { -1 }).clamp(-40, 40);
                format!("exposure {:.1}", self.stream.exposure as f32 / 10.) // i18n-ok: renderer protocol
            }
            "f-" | "f+" => {
                self.stream.aperture =
                    (self.stream.aperture + if action == "f+" { 1 } else { -1 }).clamp(14, 320);
                format!("aperture {:.1}", self.stream.aperture as f32 / 10.) // i18n-ok: renderer protocol
            }
            "dof" => {
                self.stream.dof = !self.stream.dof;
                format!("set dof {}", u8::from(self.stream.dof)) // i18n-ok: renderer protocol
            }
            "fit" => "fit".into(),
            shot if SHOTS.contains(&shot) => format!("shot {shot}"), // i18n-ok: renderer protocol
            _ => return,
        };
        let _ = self.commands.send(format!("{cmd}\n"));
    }
    /// The pointer is over a view that has been at rest, or a button goes down there: a movement may be next, and a graphics card asleep takes a while to come up to speed.
    fn wake(&mut self) {
        if self.moved.elapsed() > WAKE && self.stream.woke.is_none_or(|at| at.elapsed() > WAKE) {
            self.stream.woke = Some(Instant::now());
            let _ = self.commands.send("wake\n".into()); // i18n-ok: renderer protocol
        }
    }
    fn movement(&self, op: Scroll, at: Point<Pixels>) {
        let Some(b) = *self.stream.bounds.lock().unwrap() else {
            return;
        };
        let h = f32::from(b.size.height).max(1.);
        let cmd = match op {
            Scroll::Pan { dx, dy } => format!("pan {} {}\n", dx / h, dy / h), // i18n-ok: renderer protocol
            Scroll::Zoom { lines, y, ctrl } => {
                let x = (f32::from(at.x - b.origin.x) - f32::from(b.size.width) * 0.5) / h;
                let v = f32::from(at.y - b.origin.y) / h - 0.5;
                let z = super::super::solid::wheel_zoom(lines.then_some(y), y, ctrl);
                format!("zoom {z} {x} {v}\n") // i18n-ok: renderer protocol
            }
            Scroll::None => return,
        };
        let _ = self.commands.send(cmd);
    }

    /// The renderer's command to come closer to what is at a point of the picture.
    pub(super) fn closer(&self, at: Point<Pixels>) -> Option<String> {
        let b = (*self.stream.bounds.lock().unwrap())?;
        let h = f32::from(b.size.height).max(1.);
        let x = (f32::from(at.x - b.origin.x) - f32::from(b.size.width) * 0.5) / h;
        let y = f32::from(at.y - b.origin.y) / h - 0.5;
        Some(format!("zoom 2.5 {x} {y}")) // i18n-ok: renderer protocol
    }

    /// A point of the picture from its middle, in its heights.
    fn within(&self, at: Point<Pixels>) -> Option<(f32, f32)> {
        let b = (*self.stream.bounds.lock().unwrap())?;
        let h = f32::from(b.size.height).max(1.);
        Some(((f32::from(at.x - b.origin.x) - f32::from(b.size.width) * 0.5) / h, f32::from(at.y - b.origin.y) / h - 0.5))
    }

    /// Asks for the part under a point of the picture: the answer is `picked REF`. With `menu`, one opens there with it.
    fn pick(&mut self, at: Point<Pixels>, menu: bool) {
        let Some(b) = *self.stream.bounds.lock().unwrap() else {
            return;
        };
        self.asked.push_back(menu.then_some(at));
        let h = f32::from(b.size.height).max(1.);
        let x = (f32::from(at.x - b.origin.x) - f32::from(b.size.width) * 0.5) / h;
        let y = f32::from(at.y - b.origin.y) / h - 0.5;
        let _ = self.commands.send(format!("pick {x} {y}\n")); // i18n-ok: renderer protocol
    }

    /// Fills the picture's place and tells the renderer its size: also under the light page, so the first picture has it.
    pub(super) fn sizer(&self) -> impl IntoElement + use<> {
        let bounds = self.stream.bounds.clone();
        let (commands, sized) = (self.commands.clone(), self.stream.sized.clone());
        canvas(
            move |b, w, _| {
                let mut prior = bounds.lock().unwrap();
                if prior.as_ref().map(|p| p.size) != Some(b.size) {
                    let width = f32::from(b.size.width);
                    let height = f32::from(b.size.height);
                    if width > 1. && height > 1. {
                        let scale = w.scale_factor().min(2560. / width).min(1600. / height);
                        *sized.lock().unwrap() = Some((width * scale, height * scale));
                        let _ = commands.send(format!(
                            "size {:.0} {:.0}\n", // i18n-ok: renderer protocol
                            width * scale,
                            height * scale
                        ));
                    }
                }
                *prior = Some(b);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    pub(super) fn surface(&self, cx: &mut Context<Backplane>) -> Div {
        self.shown.draw();
        let mut pane = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(self.sizer())
            .when_some(self.stream.image.clone(), |d, i| {
                d.child(img(i).absolute().size_full().object_fit(ObjectFit::Contain))
            })
            .on_pinch(cx.listener(|app, e: &PinchEvent, _, cx| {
                let Some(p) = app.screens.studio.child.as_ref() else {
                    return;
                };
                let z = mousecfg::solid()
                    .pinch_factor(super::super::solid::pinch_zoom(e.delta), mousecfg::invert());
                let _ = p.commands.send(format!("zoom {z} 0 0\n")); // i18n-ok: renderer protocol
                cx.stop_propagation();
            }))
            .on_mouse_move(cx.listener(|app, e: &MouseMoveEvent, _, cx| {
                if let Some(Hold::On(at)) = app.screens.studio.child.as_ref().map(|p| p.stream.hold) {
                    let (dx, dy) = (f32::from(e.position.x - at.x), f32::from(e.position.y - at.y));
                    crate::screens::mgmt_live::event(app, &format!("drag {dx} {dy}"), cx); // i18n-ok: renderer protocol
                    return;
                }
                let Some(p) = app.screens.studio.child.as_mut() else {
                    return;
                };
                if let Some((at, _)) = p.stream.press {
                    let (dx, dy) = (f32::from(e.position.x - at.x), f32::from(e.position.y - at.y));
                    if dx.hypot(dy) <= CLICK {
                        return;
                    }
                    p.stream.press = None;
                }
                if p.stream.drag.is_none() {
                    p.wake();
                }
                let Some((action, old)) = p.stream.drag.as_mut() else {
                    return;
                };
                let dx = f32::from(e.position.x - old.x);
                let dy = f32::from(e.position.y - old.y);
                *old = e.position;
                match *action {
                    Action::Roll => {
                        let _ = p.commands.send(format!("roll {dx}\n")); // i18n-ok: renderer protocol
                    }
                    Action::Rotate => {
                        let _ = p.commands.send(format!("orbit {dx} {dy}\n")); // i18n-ok: renderer protocol
                    }
                    Action::Pan => p.movement(Scroll::Pan { dx, dy }, e.position),
                    Action::Zoom => {
                        let _ = p.commands.send(format!(
                            "zoom {} 0 0\n", // i18n-ok: renderer protocol
                            mousecfg::drag_zoom_factor(dy, mousecfg::invert())
                        ));
                    }
                    _ => {}
                }
            }))
            .on_scroll_wheel(cx.listener(|app, e: &ScrollWheelEvent, _, cx| {
                let Some(p) = app.screens.studio.child.as_ref() else {
                    return;
                };
                let (lines, x, y) = mousecfg::delta(&e.delta);
                p.movement(
                    mousecfg::solid().scroll(
                        mousecfg::mods(&e.modifiers),
                        lines,
                        x,
                        y,
                        mousecfg::invert(),
                    ),
                    e.position,
                );
                cx.stop_propagation();
            }));
        for button in mousecfg::BUTTONS {
            let end = |app: &mut Backplane,
                       _: &MouseUpEvent,
                       _: &mut Window,
                       cx: &mut Context<Backplane>| {
                let mut let_go = false;
                if let Some(p) = app.screens.studio.child.as_mut() {
                    match std::mem::take(&mut p.stream.hold) {
                        Hold::On(_) => let_go = true,
                        Hold::Asked(at, false) => {
                            p.stream.hold = Hold::Asked(at, true);
                            p.stream.press = None;
                        }
                        _ => {}
                    }
                    p.stream.drag = None;
                    if let Some((at, menu)) = p.stream.press.take() {
                        p.pick(at, menu);
                    }
                }
                if let_go {
                    crate::screens::mgmt_live::event(app, "up", cx);
                }
            };
            pane = pane
                .on_mouse_down(
                    button,
                    cx.listener(|app, e: &MouseDownEvent, _, _| {
                        let works = e.button == MouseButton::Left && !e.modifiers.modified() && crate::screens::mgmt_live::ready(&app.screens.mgmt);
                        if let Some(p) = app.screens.studio.child.as_mut()
                            && let Some(b) = mousecfg::button(e.button)
                        {
                            let (scheme, mods) = (mousecfg::solid(), mousecfg::mods(&e.modifiers));
                            let menu = e.button == MouseButton::Right && !e.modifiers.modified();
                            p.wake();
                            p.stream.press = (menu || scheme.selects(b, mods)).then_some((e.position, menu));
                            p.stream.drag = Some((scheme.drag(b, mods), e.position));
                            if works && let Some((x, y)) = p.within(e.position) {
                                p.stream.hold = Hold::Asked(e.position, false);
                                let _ = p.commands.send(format!("hold {x} {y}\n")); // i18n-ok: renderer protocol
                            }
                            // a double click fits, as on the light page
                            if !menu && e.click_count >= 2 && p.stream.press.take().is_some() {
                                p.stream.drag = None;
                                let _ = p.commands.send("fit\n".into()); // i18n-ok: renderer protocol
                            }
                        }
                    }),
                )
                .on_mouse_up(button, cx.listener(end))
                .on_mouse_up_out(button, cx.listener(end));
        }
        pane
    }
}

/// The track of the cut, as it was last drawn: its left edge and width.
struct Sawing(Arc<Mutex<(f32, f32)>>);
struct NoGhost;
impl Render for NoGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The rows of the panel for `Dials`.
pub(super) fn dials(d: &super::dials::Dials, light: bool, cx: &mut Context<Backplane>) -> Div {
    use super::dials::{COLOURS, CUTS, LIGHTS};
    let c = |n: &str| theme::color(light, n);
    let press = |cx: &mut Context<Backplane>, id: String| {
        let action = id.clone();
        div()
            .id(SharedString::from(format!("studio-{id}")))
            .when(crate::art::rects_on(), |d| d.relative().child(crate::art::probe_rect(format!("studio:{id}"))))
            .cursor_pointer()
            .hover(|s| s.bg(c("line")))
            .on_click(cx.listener(move |app, _, _, cx| app.studio_action(&action, cx)))
    };
    let word = |cx: &mut Context<Backplane>, id: String, key: &str, on: bool| {
        press(cx, id).px_2().py_1().when(on, |d| d.text_color(c("accent"))).child(t(key))
    };
    let stepper = |cx: &mut Context<Backplane>, key: &str, id: &str, shown: String| {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(t(key))
            .child(div().flex_1())
            .child(press(cx, format!("{id}-")).px_2().py_1().child("−"))
            .child(shown)
            .child(press(cx, format!("{id}+")).px_2().py_1().child("+"))
    };
    let head = |key: &str| div().pt_1().text_color(c("dim")).child(t(key));
    let mut colours = div().flex().gap_1();
    for (at, colour) in COLOURS {
        let own = colour.is_none();
        colours = colours.child(
            press(cx, format!("colour:{at}"))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .border_2()
                .border_color(if d.colour == at { c("accent") } else { c("line") })
                .when_some(colour, |d, v| d.bg(gpui::rgb(v)).hover(move |s| s.bg(gpui::rgb(v))))
                .when(own, |d| d.child("A")),
        );
    }
    let mut layers = div().flex().flex_wrap().gap_1();
    for (name, key, on) in [
        ("components", "sexcrandr.layer.components", d.layers[0]),
        ("solder", "sexcrandr.layer.solder", d.layers[1]),
        ("silk", "sexcrandr.layer.silk", d.layers[2]),
        ("copper", "sexcrandr.layer.copper", d.layers[3]),
    ] {
        layers = layers.child(word(cx, format!("layer:{name}"), key, on));
    }
    let mut cuts = div().flex().flex_wrap().gap_1().child(word(cx, "cut:off".into(), "sexcrandr.cut.off", d.cut.is_none()));
    for (i, (key, _)) in CUTS.iter().enumerate() {
        cuts = cuts.child(word(cx, format!("cut:{i}"), key, d.cut == Some(i)));
    }
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(270.))
        .child(head("sexcrandr.light"))
        .child(
            div()
                .flex()
                .items_center()
                .child(press(cx, "air-".into()).px_2().py_1().child("‹"))
                .child(div().flex_1().min_w_0().truncate().text_center().child(t(LIGHTS[d.light])))
                .child(press(cx, "air+".into()).px_2().py_1().child("›")),
        )
        .child(stepper(cx, "sexcrandr.around", "around", format!("{}%", d.around)))
        .child(stepper(cx, "sexcrandr.lamp", "lamp", format!("{}%", d.lamp)))
        .child(stepper(cx, "sexcrandr.turn", "turn", format!("{}°", d.turn)))
        .child(head("sexcrandr.colour"))
        .child(colours)
        .child(head("sexcrandr.layers"))
        .child(layers)
        .child(head("sexcrandr.cut"))
        .child(cuts)
        .when(d.cut.is_some(), |rows| {
            rows.child(saw(d.at, d.far, light, cx)).child(div().flex().child(word(cx, "cut:far".into(), "sexcrandr.cut.far", d.far)))
        })
}

/// Where the cut is: a track to press or drag along.
fn saw(at: i32, far: bool, light: bool, cx: &mut Context<Backplane>) -> impl IntoElement {
    let c = |n: &str| theme::color(light, n);
    let track = Arc::new(Mutex::new((0f32, 0f32)));
    let (drawn, pressed) = (track.clone(), track.clone());
    let set = |app: &mut Backplane, (left, w): (f32, f32), x: f32, cx: &mut Context<Backplane>| {
        if w > 0. {
            app.studio_action(&format!("at:{:.0}", ((x - left) / w).clamp(0., 1.) * 100.), cx);
        }
    };
    let share = at as f32 / 100.;
    div()
        .id("studio-saw")
        .relative()
        .h(px(24.))
        .w_full()
        .cursor_pointer()
        .when(crate::art::rects_on(), |d| d.child(crate::art::probe_rect("studio:saw".into())))
        .child(canvas(move |b, _, _| *drawn.lock().unwrap() = (b.left().into(), b.size.width.into()), |_, _, _, _| {}).absolute().size_full())
        .child(
            div().absolute().left_0().right_0().top(px(10.)).h(px(4.)).bg(c("line")).child(
                div().absolute().h_full().w(relative(if far { 1. - share } else { share })).when(far, |d| d.right_0()).when(!far, |d| d.left_0()).bg(c("accent")),
            ),
        )
        .child(div().absolute().top(px(5.)).left(relative(share * 0.95)).size(px(14.)).bg(c("text")))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                let at = *pressed.lock().unwrap();
                set(app, at, e.position.x.into(), cx)
            }),
        )
        .on_drag(Sawing(track), |_, _, _, cx| cx.new(|_| NoGhost))
        .on_drag_move(cx.listener(move |app, e: &DragMoveEvent<Sawing>, _, cx| {
            let at = *e.drag(cx).0.lock().unwrap();
            set(app, at, e.event.position.x.into(), cx)
        }))
}
