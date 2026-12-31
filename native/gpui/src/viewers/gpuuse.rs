//! Which graphics card draws the 3D views, for a person to see: what SexyRendr (a program of its own, `studio.rs`) says it runs on, what the light
//! viewer's last picture was made by (`solid_gpu.rs`), and the cards found. Settings shows it under "3D renderer".
use crate::i18n::{t, tf};
use super::solid::RendererMode;
use std::sync::{Mutex, atomic::{AtomicU8, Ordering}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Dedicated, Integrated, Cpu, Other }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card { pub kind: Kind, /** Vulkan, Direct3D 12...; empty when not known */ pub api: String, pub name: String }

static STUDIO: Mutex<Option<Card>> = Mutex::new(None);
static PAGE: Mutex<Option<Card>> = Mutex::new(None);
fn put(at: &Mutex<Option<Card>>, card: Option<Card>) { *at.lock().unwrap_or_else(|e| e.into_inner()) = card; }
fn get(at: &Mutex<Option<Card>>) -> Option<Card> { at.lock().unwrap_or_else(|e| e.into_inner()).clone() }

/// SexyRendr's own word on what it draws with: `gpu KIND<tab>API<tab>NAME` (native/sexcrandr_wgpu WgpuContext.cpp).
fn read(line: &str) -> Option<Card> {
    let mut parts = line.strip_prefix("gpu ")?.splitn(3, '\t');
    let kind = match parts.next()? { "dedicated" => Kind::Dedicated, "integrated" => Kind::Integrated, "cpu" => Kind::Cpu, _ => Kind::Other };
    Some(Card { kind, api: parts.next()?.into(), name: parts.next()?.trim().into() })
}
/// True when the line was that word: nothing else is in it.
pub fn studio_says(line: &str) -> bool {
    let Some(card) = read(line) else { return false };
    log::info!("SexyRendr draws on {} ({:?}, {})", card.name, card.kind, card.api);
    put(&STUDIO, Some(card)); true
}
/// The light viewer's last picture, by the tag solid.rs draws it with. Said once a change, not a picture.
pub fn page_drew(tag: &str, name: &str) {
    let kind = match tag { "dgpu" => Kind::Dedicated, "igpu" => Kind::Integrated, "cpu" => Kind::Cpu, _ => Kind::Other };
    let mut at = PAGE.lock().unwrap_or_else(|e| e.into_inner());
    if at.as_ref().is_some_and(|c| c.kind == kind && c.name == name) { return }
    *at = Some(Card { kind, api: String::new(), name: name.into() });
}
/// The setting changed: what drew the light page before says nothing about what will.
pub fn changed() { put(&PAGE, None); }
/// SexyRendr's process is gone, and with it what it said.
pub fn studio_gone() { put(&STUDIO, None); }
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn studio_kind() -> Option<Kind> { get(&STUDIO).map(|c| c.kind) }

// ---- Auto, for SexyRendr: the fastest card by its kind, until the pictures say otherwise ----
static SETTLED: AtomicU8 = AtomicU8::new(0);
const NAMES: [&str; 3] = ["", "dedicated", "integrated"];
/// Auto stays with this card from here on (none: not weighed). As `Local::studio_card` keeps it.
pub fn settle(kind: Option<Kind>) -> &'static str {
    let n = match kind { Some(Kind::Dedicated) => 1, Some(Kind::Integrated) => 2, _ => 0 };
    SETTLED.store(n, Ordering::Relaxed); NAMES[n as usize]
}
pub fn settled(kept: &str) { SETTLED.store(NAMES.iter().position(|n| *n == kept).unwrap_or(0) as u8, Ordering::Relaxed); }
/// What SexyRendr is started with: the setting, or what Auto settled on.
pub fn studio_card() -> &'static str {
    let mode = RendererMode::current();
    match NAMES[SETTLED.load(Ordering::Relaxed) as usize] { "" => mode.name(), card if mode == RendererMode::Auto => card, _ => mode.name() }
}
/// How SexyRendr kept up with one movement: `pace PICTURES SECONDS LONGEST_WAIT_MS MEAN_DRAW_MS SAMPLES WIDTH HEIGHT`.
#[cfg_attr(target_os = "linux", allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace { pub pictures: u32, pub draw_ms: f32, pub samples: u32 }
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn pace(line: &str) -> Option<Pace> {
    let v: Vec<&str> = line.strip_prefix("pace ")?.split_whitespace().collect();
    let p = Pace { pictures: v.first()?.parse().ok()?, draw_ms: v.get(3)?.parse().ok()?, samples: v.get(4)?.parse::<u32>().ok()?.max(1) };
    (p.draw_ms.is_finite() && p.draw_ms > 0.0).then_some(p)
}
#[cfg_attr(target_os = "linux", allow(dead_code))]
impl Pace {
    /// Under some 35 pictures a second by the card's own work, over enough of them to tell: the first few after a rest are slow on a card that slept
    /// (40 ms each on an RTX 3060 that then takes 10), and say nothing of the card.
    pub fn slow(&self) -> bool { self.pictures >= 20 && self.draw_ms > 28.0 }
    /// A clear win only: a quarter less time for the same picture. Near a tie the view would go from card to card for nothing.
    pub fn beats(&self, other: &Pace) -> bool { self.pictures >= 8 && self.draw_ms / self.samples as f32 * other.samples as f32 <= other.draw_ms * 0.75 }
}
/// The card to weigh against the one that draws: only where the machine has both kinds.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn other_card(now: Option<Kind>, found: &[Card]) -> Option<&'static str> {
    let has = |k| found.iter().any(|c| c.kind == k);
    if !has(Kind::Dedicated) || !has(Kind::Integrated) { return None }
    match now? { Kind::Dedicated => Some("integrated"), Kind::Integrated => Some("dedicated"), _ => None }
}

fn say(c: &Card) -> String {
    let kind = match c.kind { Kind::Dedicated => t("gpui.gpuuse.dedicated"), Kind::Integrated => t("gpui.gpuuse.integrated"), Kind::Cpu => t("gpui.gpuuse.cpu"), Kind::Other => String::new() };
    [c.name.clone(), kind, c.api.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}
fn lines(studio: Option<Card>, page: Option<Card>, found: &[Card]) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(c) = studio { out.push(tf("gpui.gpuuse.studio", &[("card", say(&c).into())])); }
    if let Some(c) = page { out.push(tf("gpui.gpuuse.page", &[("card", say(&c).into())])); }
    let cards: Vec<String> = found.iter().filter(|c| c.kind != Kind::Cpu).map(say).collect();
    if !cards.is_empty() { out.push(tf("gpui.gpuuse.found", &[("cards", cards.join(", ").into())])); }
    out
}
/// What Settings says under "3D renderer". The cards are looked for away from the window's thread, once: the lines have them from the next look on.
pub fn note() -> String {
    format!("{}\n{}", t("gpui.gpuuse.note"), cards()).trim_end().to_owned() // i18n-ok: joins translated words
}
/// The cards that draw and the ones found, a line each.
pub fn cards() -> String {
    lines(get(&STUDIO), get(&PAGE), &super::solid_gpu::found()).join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test] fn the_renderers_word_is_read_whole() {
        let c = read("gpu dedicated\tVulkan\tNVIDIA GeForce RTX 4060 Laptop GPU").unwrap();
        assert_eq!((c.kind, c.api.as_str(), c.name.as_str()), (Kind::Dedicated, "Vulkan", "NVIDIA GeForce RTX 4060 Laptop GPU"));
        assert_eq!(read("gpu other\t\tCard").unwrap(), Card { kind: Kind::Other, api: String::new(), name: "Card".into() });
        for no in ["gpu", "gpu dedicated", "loaded", "status gpu"] { assert!(read(no).is_none(), "{no}"); }
    }
    #[test] fn auto_moves_only_for_a_clear_win_on_a_machine_with_two_cards() {
        let p = |line: &str| pace(line).unwrap();
        let slow = p("pace 40 2.0 120 45.5 1 1400 900");
        assert_eq!(slow, Pace { pictures: 40, draw_ms: 45.5, samples: 1 });
        assert!(slow.slow() && !p("pace 40 1.0 30 20 1 1400 900").slow() && !p("pace 3 0.2 90 80 1 1400 900").slow(), "a few pictures say little");
        assert!(!p("pace 5 0.2538 65.9286 50.5327 1 866 838 14 1.06354").slow() && !p("pace 11 0.400819 78.3936 34.3639 1 866 838 53 1.08062").slow(), "a card that slept");
        assert!(p("pace 16 0.4 30 20 1 1400 900").beats(&slow));
        assert!(!p("pace 16 0.7 60 40 1 1400 900").beats(&slow), "near a tie it stays");
        assert!(p("pace 16 1.0 60 40 4 1400 900").beats(&slow), "four samples in that time are more, not the same");
        for no in ["pace", "pace 1 2 3", "pace 40 2 1 0 1 9 9", "pace 40 2 1 NaN 1 9 9", "status rt"] { assert!(pace(no).is_none(), "{no}"); }
        let card = |kind| Card { kind, api: String::new(), name: String::new() };
        let two = [card(Kind::Integrated), card(Kind::Dedicated)];
        assert_eq!(other_card(Some(Kind::Dedicated), &two), Some("integrated"));
        assert_eq!(other_card(Some(Kind::Integrated), &two), Some("dedicated"));
        assert_eq!(other_card(Some(Kind::Dedicated), &two[1..]), None);
        assert_eq!(other_card(Some(Kind::Cpu), &two), None);
    }
    #[test] fn settings_names_the_card_of_each_viewer_and_leaves_software_out_of_the_cards_found() {
        let card = |kind, api: &str, name: &str| Card { kind, api: api.into(), name: name.into() };
        let found = [card(Kind::Integrated, "", "Iris"), card(Kind::Dedicated, "", "RTX"), card(Kind::Cpu, "", "llvmpipe")];
        let said = lines(Some(card(Kind::Dedicated, "Vulkan", "RTX")), Some(card(Kind::Integrated, "", "Iris")), &found);
        assert_eq!(said.len(), 3);
        assert!(said[0].contains("RTX") && said[0].contains("Vulkan") && !said[0].contains("Iris"), "{said:?}");
        assert!(said[1].contains("Iris") && !said[1].contains("RTX"), "{said:?}");
        assert!(said[2].contains("Iris") && said[2].contains("RTX") && !said[2].contains("llvmpipe"), "{said:?}");
        assert!(lines(None, None, &found[2..]).is_empty());
    }
}
