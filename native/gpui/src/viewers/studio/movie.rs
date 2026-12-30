//! The film of the board once around, saved as finished as a picture (`film SECONDS FILE` in the renderer's README): where it is written,
//! how far it is, and the row that says so under the picture.
use super::snap_dir;
use crate::{
    i18n::{t, tf},
    theme,
};
use gpui::{prelude::*, *};
use std::{path::PathBuf, time::Instant};

/// Once around in this many seconds: slow enough to look at the parts.
const SECONDS: u32 = 8;

pub(super) struct Movie {
    file: PathBuf,
    done: u32,
    all: u32,
    began: Instant,
    whole: bool,
}

/// What the renderer said of it.
#[derive(Debug, PartialEq)]
pub(super) enum Said {
    /// Pictures done, and of how many.
    At(u32, u32),
    Whole,
    Stopped,
    Failed(String),
}

pub(super) fn said(event: &str) -> Option<Said> {
    let rest = event.strip_prefix("film ")?;
    Some(match rest.split_once(' ').unwrap_or((rest, "")) {
        ("ok", _) => Said::Whole,
        ("stopped", _) => Said::Stopped,
        ("failed", why) => Said::Failed(why.into()),
        (done, all) => Said::At(done.parse().ok()?, all.parse().ok().filter(|&n| n > 0)?),
    })
}

/// Seconds that are left, once there is a picture to judge by.
fn left(done: u32, all: u32, took: f32) -> Option<f32> {
    (done > 0).then(|| took / done as f32 * all.saturating_sub(done) as f32)
}

impl Movie {
    /// A new one, and what to tell the renderer.
    pub fn begin() -> Option<(Self, String)> {
        let dir = snap_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        let file = dir.join(format!("studio-{stamp}.mp4"));
        let line = file.to_str().filter(|v| !v.contains(['\n', '\r'])).map(|v| format!("film {SECONDS} {v}\n"))?; // i18n-ok: renderer protocol
        Some((Self { file, done: 0, all: 1, began: Instant::now(), whole: false }, line))
    }
    pub fn at(&mut self, done: u32, all: u32) {
        (self.done, self.all) = (done, all);
    }
    /// It is whole: its name, and it stays.
    pub fn keep(mut self) -> String {
        self.whole = true;
        self.file.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn row(&self, light: bool, stop: impl IntoElement) -> Div {
        let c = |n: &str| theme::color(light, n);
        let share = self.done as f32 / self.all as f32;
        let mut what = format!("{} · {:.0} %", t("sexcrandr.movie"), share * 100.); // i18n-ok: joins translated words
        if let Some(s) = left(self.done, self.all, self.began.elapsed().as_secs_f32()) {
            let (key, n) = if s >= 90. { ("sexcrandr.movie.min", (s / 60.).ceil()) } else { ("sexcrandr.movie.sec", s.ceil()) };
            what += &format!(" · {}", tf(key, &[("n", format!("{n}").into())])); // i18n-ok: joins translated words
        }
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .border_t_1()
            .border_color(c("line"))
            .bg(c("raise"))
            .text_color(c("text"))
            .child(div().flex_none().child(what))
            .child(div().flex_1().min_w_0().h(px(5.)).bg(c("line")).child(div().h_full().w(relative(share)).bg(c("accent"))))
            .child(stop)
    }
}

/// Half a film cannot be played: nothing stays of one that was not finished, also when the renderer ended with it.
impl Drop for Movie {
    fn drop(&mut self) {
        if !self.whole {
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn what_the_renderer_says_is_read() {
        assert_eq!(said("film 3 240"), Some(Said::At(3, 240)));
        assert_eq!(said("film ok"), Some(Said::Whole));
        assert_eq!(said("film stopped"), Some(Said::Stopped));
        assert_eq!(said("film failed encoder 0x80004005"), Some(Said::Failed("encoder 0x80004005".into())));
        for other in ["film", "film 3", "film x 3", "film 3 0", "frame 1 2"] {
            assert_eq!(said(other), None, "{other}");
        }
    }

    #[test]
    fn the_rest_is_judged_by_what_is_done() {
        assert_eq!(left(0, 240, 9.), None);
        assert_eq!(left(60, 240, 30.), Some(90.));
        assert_eq!(left(240, 240, 30.), Some(0.));
    }

    #[test]
    fn only_a_whole_film_stays() {
        let dir = std::env::temp_dir().join(format!("bp-movie-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for whole in [false, true] {
            let file = dir.join("a.mp4");
            std::fs::write(&file, b"x").unwrap();
            let movie = Movie { file: file.clone(), done: 1, all: 2, began: Instant::now(), whole: false };
            if whole { assert_eq!(movie.keep(), "a.mp4") } else { drop(movie) }
            assert_eq!(file.exists(), whole);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
