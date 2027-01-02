//! SexyRendr on another card without leaving the picture. A renderer takes its card as it starts, so a second one is started out of sight, on the same
//! board; the one on show goes only when the second has a picture of the same view. Two things ask for it: the "3D renderer" setting, and Auto, which
//! weighs the other card when the one that draws is slow for this board (`gpuuse.rs` says when, and which of the two wins).
use super::*;
use crate::viewers::{gpuuse::{self, Kind, Pace}, solid_gpu};

/// Pictures drawn out of sight to weigh a card.
const WEIGHED: u32 = 16;
/// How long the view on show has been at rest before a renderer is started to weigh the other card, and before it is weighed: the two would slow
/// each other.
const LEFT_ALONE: Duration = Duration::from_secs(3);
const REST: Duration = Duration::from_millis(1200);

#[derive(Debug, PartialEq)]
enum Step {
    /// Its first picture is not here.
    Opening,
    /// It is ready, and is weighed as soon as the view on show rests.
    Waiting,
    /// It draws: pictures still to ask for.
    Weighing(u32),
    /// It takes over as soon as no button is held on the view on show.
    Ready,
    /// The renderer on show was asked where its view stands.
    Asking,
    /// It was told that view: its next picture is the one to show.
    Placed,
}
pub(super) struct Next {
    pane: ChildPane,
    /// The pace it has to beat; none when the person chose its card.
    beat: Option<Pace>,
    step: Step,
    since: Instant,
    card: String,
    on: &'static str,
}
impl Next {
    pub(super) fn is(&self, started: Instant) -> bool {
        self.pane.started == started
    }
    fn go(&mut self, step: Step) {
        self.step = step;
        self.since = Instant::now();
    }
}

impl ChildPane {
    /// What the person set on the renderer on show, and the size of its picture.
    fn like(&mut self, old: &ChildPane) {
        let (s, mut say) = (&old.stream, String::new());
        if let Some((w, h)) = *s.sized.lock().unwrap() {
            say += &format!("size {w:.0} {h:.0}\n"); // i18n-ok: renderer protocol
        }
        for (set, line) in [
            (old.back != "0", format!("background {}", old.back)), // i18n-ok: renderer protocol
            (s.realtime, "set realtime 1".to_owned()), // i18n-ok: renderer protocol
            (!s.mat, "set mat 0".to_owned()), // i18n-ok: renderer protocol
            (!s.dof, "set dof 0".to_owned()), // i18n-ok: renderer protocol
            (old.ortho, "set ortho 1".to_owned()), // i18n-ok: renderer protocol
            (s.exposure != 0, format!("exposure {:.1}", s.exposure as f32 / 10.)), // i18n-ok: renderer protocol
            (s.aperture != 180, format!("aperture {:.1}", s.aperture as f32 / 10.)), // i18n-ok: renderer protocol
        ] {
            if set {
                say += &line;
                say.push('\n');
            }
        }
        say += &s.dials.all();
        let _ = self.commands.send(say);
        let to = &mut self.stream;
        (to.realtime, to.mat, to.dof) = (s.realtime, s.mat, s.dof);
        (to.exposure, to.aperture, to.dials) = (s.exposure, s.aperture, s.dials.clone());
    }
}

impl Backplane {
    /// Starts the second renderer. False when there is none on show to stand in until it is ready.
    fn studio_next(&mut self, card: &'static str, beat: Option<Pace>, cx: &mut Context<Self>) -> bool {
        let st = &mut self.screens.studio;
        st.next = None;
        let Some(old) = st.child.as_ref().filter(|p| p.ready() && !p.waiting) else {
            return false;
        };
        let home = st.home();
        let Some(mut pane) = ChildPane::start_on(Some(&old.scene.clone()), home.as_deref(), card, beat.is_some(), cx) else {
            return false;
        };
        let st = &mut self.screens.studio;
        let Some(old) = st.child.as_ref() else { return false };
        pane.like(old);
        pane.back = old.back.clone();
        pane.aiming = false;
        pane.arrived = old.arrived;
        pane.board = old.board.clone();
        st.next = Some(Next { pane, beat, step: Step::Opening, since: Instant::now(), card: String::new(), on: card });
        self.studio_tick(cx);
        true
    }

    /// The setting was changed. True when the renderer on show stays: it is on that card already, or it stands in until the other is ready.
    pub(super) fn studio_other_card(&mut self, cx: &mut Context<Self>) -> bool {
        (self.screens.studio.next, self.screens.studio.weigh) = (None, None);
        let card = gpuuse::studio_card();
        let now = self.screens.studio.child.as_ref().map(|_| gpuuse::studio_kind()).unwrap_or_default();
        if card == "cpu" {
            return false;
        }
        if now == Some(if card == "integrated" { Kind::Integrated } else { Kind::Dedicated }) {
            return true;
        }
        self.studio_next(card, None, cx)
    }

    /// How the renderer on show kept up with the last movement.
    pub(super) fn studio_pace(&mut self, pace: Pace) {
        let auto = RendererMode::current() == RendererMode::Auto;
        let st = &mut self.screens.studio;
        let Some(p) = st.child.as_mut() else { return };
        p.slow = if pace.slow() { p.slow + 1 } else { 0 };
        if !auto || p.slow < 2 || p.film.is_some() || st.next.is_some() || st.weighed.contains(&p.scene) {
            return;
        }
        let Some(other) = gpuuse::other_card(gpuuse::studio_kind(), &solid_gpu::found()) else { return };
        if st.weigh.is_none() {
            times(&format!("Auto: slow here, {:.0} ms a picture; the {other} card is weighed next", pace.draw_ms)); // i18n-ok: log
        }
        st.weigh = Some((other, pace));
    }

    /// Where the view on show stands: the second renderer goes there.
    pub(super) fn studio_stands(&mut self, look: &str) {
        if let Some(n) = self.screens.studio.next.as_mut().filter(|n| n.step == Step::Asking) {
            let _ = n.pane.commands.send(format!("{look}\n"));
            n.go(Step::Placed);
        }
    }

    pub(super) fn studio_next_says(&mut self, event: &str, image: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        let st = &mut self.screens.studio;
        let Some(n) = st.next.as_mut() else { return };
        if event.starts_with("gpu ") {
            n.card = event.to_owned();
        }
        n.pane.drawn |= event == "loaded";
        if let Some(pace) = gpuuse::pace(event)
            && n.step == Step::Weighing(0)
            && let Some(beat) = n.beat
        {
            let won = pace.beats(&beat);
            times(&format!("Auto: {:.0} ms a picture there, {:.0} here: {}", pace.draw_ms, beat.draw_ms, if won { "it moves" } else { "it stays" })); // i18n-ok: log
            if won { self.studio_take_over() } else { st.next = None }
            return;
        }
        let Some(image) = image else { return };
        n.pane.stream.image = Some(image);
        let fields: Vec<_> = event.split_whitespace().collect();
        let quick = fields.get(4) == Some(&"0");
        if let [_, _, _, _, _, ortho, view] = fields.as_slice() {
            n.pane.ortho = *ortho == "1";
            n.pane.view = view.to_string();
            n.pane.pictured = [true, n.pane.pictured[1] || !quick];
            n.pane.status = if quick { t("sexcrandr.realtime") } else { String::new() };
        }
        match n.step {
            Step::Opening if n.beat.is_some() => n.go(Step::Waiting),
            Step::Opening => self.studio_take_over(),
            Step::Weighing(left) if left > 0 => {
                n.step = Step::Weighing(left - 1);
                if left > 1 {
                    let _ = n.pane.commands.send("orbit 0 0\n".into()); // i18n-ok: renderer protocol
                }
            }
            Step::Placed if quick => self.studio_adopt(cx),
            _ => {}
        }
    }
    /// Asks the renderer on show where its view stands, once no button is held on it.
    fn studio_take_over(&mut self) {
        let st = &mut self.screens.studio;
        if let (Some(p), Some(n)) = (&st.child, &mut st.next) {
            n.step = Step::Ready;
            if p.stream.drag.is_some() {
                return;
            }
            let _ = p.commands.send("look?\n".into()); // i18n-ok: renderer protocol
            n.go(Step::Asking);
        }
    }

    /// The second renderer takes the place of the one on show, which ends.
    fn studio_adopt(&mut self, cx: &mut Context<Self>) {
        let st = &mut self.screens.studio;
        let (Some(n), Some(old)) = (st.next.take(), st.child.as_mut()) else { return };
        let mut p = n.pane;
        p.generation = old.generation;
        p.inspector = old.inspector;
        p.stream.bounds = Arc::new(Mutex::new(*old.stream.bounds.lock().unwrap()));
        p.stream.sized = Arc::new(Mutex::new(*old.stream.sized.lock().unwrap()));
        p.hurry();
        p.dependencies = old.dependencies.clone();
        *old = p;
        gpuuse::studio_says(&n.card);
        if n.beat.is_some() {
            self.local.studio_card = gpuuse::settle(gpuuse::studio_kind()).into();
            self.local.save();
        }
        cx.notify();
    }

    /// Its waits. False from the renderer's own `tick` means it ended or never drew.
    pub(super) fn studio_next_tick(&mut self, cx: &mut Context<Self>) {
        let st = &mut self.screens.studio;
        if st.next.is_none()
            && st.parked.is_none()
            && let Some((card, pace)) = st.weigh
            && let Some(p) = st.child.as_ref().filter(|p| p.stream.drag.is_none() && p.moved.elapsed() > LEFT_ALONE)
        {
            let scene = p.scene.clone();
            st.weigh = None;
            st.weighed.push(scene);
            self.studio_next(card, Some(pace), cx);
            return;
        }
        let Some(n) = st.next.as_mut() else { return };
        let Some(p) = st.child.as_ref() else {
            st.next = None;
            return;
        };
        if (&n.pane.scene, &n.pane.modified) != (&p.scene, &p.modified) {
            // another board, or a save, came to the one on show meanwhile
            if p.ready() {
                let (on, beat) = (n.on, n.beat);
                self.studio_next(on, beat, cx);
            }
            return;
        }
        let busy = p.stream.drag.is_some() || p.moved.elapsed() < REST;
        let waited = n.since.elapsed();
        if !n.pane.tick() {
            let chosen = n.beat.is_none();
            st.next = None;
            if chosen {
                // the card asked for does not draw: the usual start says so, with Retry
                gpuuse::studio_gone();
                st.clear(&self.tx);
                cx.notify();
            }
            return;
        }
        match n.step {
            Step::Ready => self.studio_take_over(),
            Step::Waiting if !busy => {
                n.go(Step::Weighing(WEIGHED));
                let _ = n.pane.commands.send("orbit 0 0\n".into()); // i18n-ok: renderer protocol
            }
            // the person moved the view meanwhile: that measure says nothing
            Step::Weighing(_) if p.moved.elapsed() < Duration::from_millis(400) => n.go(Step::Waiting),
            Step::Weighing(_) if waited > Duration::from_secs(20) => st.next = None,
            // an engine that does not answer: its own first view will do
            Step::Asking | Step::Placed if waited > Duration::from_secs(2) => self.studio_adopt(cx),
            _ => {}
        }
    }
}
