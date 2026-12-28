//! Finding and reading the QR codes in a picture.
//!
//! Two readers, because each misses what the other finds. rxing (a port of
//! ZXing) is quick on a large screenshot and reads light-on-dark codes; rqrr
//! copes better with low contrast and with a code photographed at an angle.
//! They take turns until one finds something:
//!
//!   1. rxing on the whole picture
//!   2. both on a smaller copy, for photos
//!   3. rqrr on the picture in pieces, for a small code in a large screenshot

use image::{DynamicImage, GrayImage, Luma};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Longest side of the smaller copy. Shrinking a photo averages its noise
/// away, which helps both readers.
const SMALL: u32 = 1600;
/// Side of a piece, and how far neighbours overlap so that a code on a seam
/// is whole in one of them. Pieces keep rqrr's time in check: on a noisy
/// 12-megapixel photo it takes seconds when given the picture whole.
const PIECE: u32 = 1000;
const OVERLAP: u32 = 400;

/// A code's text and the top left of where it was found.
struct Found {
    text: String,
    x: f32,
    y: f32,
}

/// The text of every QR code in the picture, top to bottom. Empty when there
/// is none.
pub fn read_codes(img: &DynamicImage) -> Vec<String> {
    let full = on_white(img);
    let mut found = quietly(|| with_rxing(&full));
    if found.is_empty() && full.width().max(full.height()) > SMALL {
        let small = image::imageops::thumbnail(&full, scaled(&full, full.width()), scaled(&full, full.height()));
        found = quietly(|| with_rxing(&small));
        if found.is_empty() {
            found = quietly(|| with_rqrr(&small));
        }
    }
    if found.is_empty() {
        found = in_pieces(&full);
    }
    found.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut texts: Vec<String> = Vec::new();
    for f in found {
        if !f.text.is_empty() && !texts.contains(&f.text) {
            texts.push(f.text);
        }
    }
    texts
}

/// `side` of `img` at the scale that makes its longest side `SMALL`.
fn scaled(img: &GrayImage, side: u32) -> u32 {
    let longest = img.width().max(img.height()) as u64;
    (side as u64 * SMALL as u64 / longest).max(1) as u32
}

fn in_pieces(img: &GrayImage) -> Vec<Found> {
    let (w, h) = img.dimensions();
    let starts = |side: u32| (0..side.saturating_sub(OVERLAP).max(1)).step_by((PIECE - OVERLAP) as usize);
    let mut found = Vec::new();
    for top in starts(h) {
        for left in starts(w) {
            let piece = image::imageops::crop_imm(img, left, top, PIECE.min(w - left), PIECE.min(h - top)).to_image();
            let here = quietly(|| with_rqrr(&piece));
            found.extend(here.into_iter().map(|f| Found { x: f.x + left as f32, y: f.y + top as f32, ..f }));
        }
    }
    found
}

/// Grayscale, with transparent areas white: a code saved without a background
/// is black squares on nothing, and "nothing" is usually stored as black.
fn on_white(img: &DynamicImage) -> GrayImage {
    if !img.color().has_alpha() {
        return img.to_luma8();
    }
    let la = img.to_luma_alpha8();
    GrayImage::from_fn(la.width(), la.height(), |x, y| {
        let [l, a] = la.get_pixel(x, y).0;
        let (l, a) = (l as u32, a as u32);
        Luma([((l * a + 255 * (255 - a) + 127) / 255) as u8])
    })
}

/// A reader that trips over a strange picture has found nothing; the next one
/// still gets its turn.
fn quietly(f: impl FnOnce() -> Vec<Found>) -> Vec<Found> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_default()
}

fn with_rxing(img: &GrayImage) -> Vec<Found> {
    use rxing::{BarcodeFormat, DecodeHintValue, DecodeHints};
    let mut hints = DecodeHints::default()
        .with(DecodeHintValue::PossibleFormats([BarcodeFormat::QR_CODE].into()))
        .with(DecodeHintValue::TryHarder(true))
        .with(DecodeHintValue::AlsoInverted(true));
    let (w, h) = img.dimensions();
    rxing::helpers::detect_multiple_in_luma_with_hints(img.as_raw().clone(), w, h, &mut hints)
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let least = |f: fn(&rxing::Point) -> f32| r.getPoints().iter().map(f).fold(f32::MAX, f32::min);
            Found { text: r.getText().to_string(), x: least(|p| p.x), y: least(|p| p.y) }
        })
        .collect()
}

fn with_rqrr(img: &GrayImage) -> Vec<Found> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| img.get_pixel(x as u32, y as u32)[0]);
    prepared
        .detect_grids()
        .iter()
        .filter_map(|grid| {
            let (_, text) = grid.decode().ok()?;
            let x = grid.bounds.iter().map(|p| p.x).min()? as f32;
            let y = grid.bounds.iter().map(|p| p.y).min()? as f32;
            Some(Found { text, x, y })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::make::{draw, Correction};
    use image::imageops;

    const URL: &str = "https://example.com/some/path?x=123";

    /// A code a few pixels per square, as it would appear on a web page.
    fn code(text: &str, size: u32) -> GrayImage {
        draw(text, Correction::Medium, size).unwrap()
    }

    fn read(img: GrayImage) -> Vec<String> {
        read_codes(&DynamicImage::ImageLuma8(img))
    }

    /// A deterministic stand-in for a page of text.
    fn page(w: u32, h: u32, paper: u8) -> GrayImage {
        let mut r = 1u32;
        let mut img = GrayImage::from_pixel(w, h, Luma([paper]));
        for y in (20..h - 20).step_by(24) {
            for x in (20..w - 20).step_by(9) {
                r = r.wrapping_mul(1664525).wrapping_add(1013904223);
                for i in 0..(r >> 20) % 7 {
                    for j in 0..12 {
                        if (r >> ((i + j) % 20)) & 1 == 1 {
                            img.put_pixel(x + i, y + j, Luma([255 - paper]));
                        }
                    }
                }
            }
        }
        img
    }

    /// The code as a camera held at an angle would see it.
    fn photograph(code: &GrayImage, turn: f32, tilt: f32, scale: f32, noise: i32) -> GrayImage {
        let (w, h) = (3000u32, 2250u32);
        let (sin, cos) = turn.sin_cos();
        let half = code.width() as f32 / 2.0;
        let mut r = 7u32;
        GrayImage::from_fn(w, h, |x, y| {
            let (dx, dy) = ((x as f32 - w as f32 / 2.0) / scale, (y as f32 - h as f32 / 2.0) / scale);
            let d = 1.0 - tilt * dx / half;
            let (dx, dy) = (dx / d, dy / d);
            let (u, v) = (dx * cos + dy * sin + half, dy * cos - dx * sin + half);
            r = r.wrapping_mul(1664525).wrapping_add(1013904223);
            let grain = (r >> 16) as i32 % (2 * noise + 1) - noise;
            let light = 0.55 + 0.45 * x as f32 / w as f32;
            let side = code.width() as f32;
            let p = if u < 0.0 || v < 0.0 || u >= side || v >= side { 120 } else { code.get_pixel(u as u32, v as u32)[0] };
            Luma([((p as f32 * light) as i32 + grain).clamp(0, 255) as u8])
        })
    }

    #[test]
    fn reads_a_small_code_in_a_5k_screenshot() {
        let page = page(5120, 2880, 255);
        // The last two sit across the seams between pieces.
        for (x, y) in [(3000, 1500), (1000, 700), (40, 2650), (530, 530), (4930, 2330)] {
            let mut shot = page.clone();
            imageops::overlay(&mut shot, &code(URL, 150), x, y);
            assert_eq!(read(shot), [URL], "at {x},{y}");
        }
    }

    #[test]
    fn reads_several_codes_top_to_bottom() {
        let mut shot = page(1600, 1200, 255);
        imageops::overlay(&mut shot, &code("lower", 200), 100, 800);
        imageops::overlay(&mut shot, &code("upper", 200), 1100, 200);
        assert_eq!(read(shot), ["upper", "lower"]);
    }

    #[test]
    fn a_code_shown_twice_is_read_once() {
        let mut shot = page(1600, 1200, 255);
        imageops::overlay(&mut shot, &code(URL, 200), 100, 800);
        imageops::overlay(&mut shot, &code(URL, 200), 1100, 200);
        assert_eq!(read(shot), [URL]);
    }

    #[test]
    fn reads_light_on_dark() {
        let mut dark = code(URL, 250);
        imageops::invert(&mut dark);
        let mut shot = page(2560, 1440, 10);
        imageops::overlay(&mut shot, &dark, 900, 500);
        assert_eq!(read(shot), [URL]);
    }

    #[test]
    fn reads_low_contrast() {
        let mut faint = code(URL, 300);
        faint.pixels_mut().for_each(|p| p[0] = if p[0] < 128 { 90 } else { 170 });
        assert_eq!(read(faint), [URL]);
    }

    #[test]
    fn reads_a_tilted_noisy_photo() {
        let code = code(URL, 150);
        assert_eq!(read(photograph(&code, 0.35, 0.25, 6.0, 25)), [URL]);
        assert_eq!(read(photograph(&code, 1.0, 0.15, 3.0, 40)), [URL]);
    }

    #[test]
    fn reads_a_code_with_no_background() {
        let code = code(URL, 300);
        let clear = image::RgbaImage::from_fn(code.width(), code.height(), |x, y| {
            image::Rgba([0, 0, 0, 255 - code.get_pixel(x, y)[0]])
        });
        assert_eq!(read_codes(&DynamicImage::ImageRgba8(clear)), [URL]);
    }

    #[test]
    fn finds_nothing_where_there_is_nothing() {
        assert!(read(page(2560, 1440, 255)).is_empty());
        assert!(read(GrayImage::from_pixel(1, 1, Luma([0]))).is_empty());
        assert!(read(GrayImage::from_pixel(3000, 2, Luma([0]))).is_empty());
    }
}
