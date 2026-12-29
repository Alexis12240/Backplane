//! One picture of the renderer's stream (`--serve`): `frame <bytes> <w> <h> <samples> <ortho> <view>` and a JPEG, or, when the window asked
//! for `--raw`, `raw` with the same fields and the picture's BGRA pixels. A renderer that does not know `--raw` sends JPEG.
use gpui::RenderImage;
use std::{io::Read, sync::Arc};

const MOST: usize = 16 * 1024 * 1024;

/// Whether a line of the renderer is a picture's header: its bytes follow.
pub(super) fn header(line: &str) -> bool {
    line.starts_with("frame ") || line.starts_with("raw ")
}

type Said = (String, Option<Vec<u8>>);
/// Of the pictures that came one after another while the window was busy, the last: drawing the ones before it would only show the past.
/// What came after them and is no picture is `held` for the next turn.
pub(super) fn newest(mut now: Said, mut next: impl FnMut() -> Option<Said>, held: &mut Option<Said>) -> Said {
    while header(&now.0) {
        match next() {
            Some(said) if header(&said.0) => now = said,
            said => {
                *held = said;
                break;
            }
        }
    }
    now
}

/// The bytes after a picture's header; None when there are fewer, none or too many, or not a raw picture's `w * h * 4`.
pub(super) fn read(header: &str, reader: &mut impl Read) -> Option<Vec<u8>> {
    let len = header.split_whitespace().nth(1)?.parse::<usize>().ok()?;
    if !(1..=MOST).contains(&len) {
        return None;
    }
    if header.starts_with("raw ") {
        let (w, h) = size(header)?;
        if (w as usize).checked_mul(h as usize)?.checked_mul(4)? != len {
            return None;
        }
    }
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn size(header: &str) -> Option<(u32, u32)> {
    let mut n = header.split_whitespace().skip(2).map(|n| n.parse::<u32>().ok());
    Some((n.next()??, n.next()??))
}

/// The picture to draw. A raw one is taken as it is, without a copy.
pub(super) fn decode(header: &str, bytes: Vec<u8>) -> Option<Arc<RenderImage>> {
    if !header.starts_with("raw ") {
        return super::super::browser::decode_jpeg(&bytes);
    }
    let (w, h) = size(header)?;
    let pixels = image::RgbaImage::from_raw(w, h, bytes)?; // gpui's image container holds BGRA
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test]
    fn a_busy_window_goes_on_with_the_newest_picture_and_loses_no_word() {
        let said = |s: &str| (s.to_string(), None);
        let mut rest = [said("raw 2"), said("raw 3"), said("picked U1"), said("raw 4")].into_iter();
        let mut held = None;
        assert_eq!(newest(said("raw 1"), || rest.next(), &mut held).0, "raw 3");
        assert_eq!(held.take().unwrap().0, "picked U1");
        assert_eq!(newest(said("picked U1"), || panic!("a word is not a picture"), &mut held).0, "picked U1");
        assert_eq!(newest(rest.next().unwrap(), || None, &mut held).0, "raw 4");
        assert!(held.is_none());
    }
}
