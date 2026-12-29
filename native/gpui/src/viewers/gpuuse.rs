//! Which graphics card draws the 3D views, for a person to see: what SexyRendr (a program of its own, `studio.rs`) says it runs on, what the light
//! viewer's last picture was made by (`solid_gpu.rs`), and the cards found. Settings shows it under "3D renderer".
use crate::i18n::{t, tf};
use std::sync::Mutex;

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
/// The setting changed: what drew before says nothing about what will.
pub fn changed() { put(&STUDIO, None); put(&PAGE, None); }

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
