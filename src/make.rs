//! Drawing text as a QR code.

use image::{GrayImage, Luma};
use qrcode::{bits, Color, EcLevel, QrCode};

/// The most any QR code holds, in its most compact form (digits only).
const MOST_CHARACTERS: usize = 7089;
/// The blank border a scanner needs around the code, in squares.
const BORDER: u32 = 4;
/// Never draw a square smaller than this, whatever size was asked for: a very
/// dense code comes out larger instead of unreadable.
const SMALLEST_SQUARE: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Correction {
    Low,
    Medium,
    Quartile,
    High,
}

/// Whether the text fits in a QR code at all.
pub fn fits(text: &str) -> bool {
    !text.is_empty() && text.len() <= MOST_CHARACTERS && bits::encode_auto(text.as_bytes(), EcLevel::L).is_ok()
}

/// The text as a QR code, at most `size` pixels wide unless that would make
/// it too fine to scan. Uses the error correction asked for, or the highest
/// level below it that the text fits in. None when it fits in none.
pub fn draw(text: &str, correction: Correction, size: u32) -> Option<GrayImage> {
    if !fits(text) {
        return None;
    }
    let levels = [EcLevel::H, EcLevel::Q, EcLevel::M, EcLevel::L];
    let start = match correction {
        Correction::High => 0,
        Correction::Quartile => 1,
        Correction::Medium => 2,
        Correction::Low => 3,
    };
    let code = levels[start..].iter().find_map(|level| QrCode::with_error_correction_level(text, *level).ok())?;

    let width = code.width() as u32;
    let square = (size / (width + 2 * BORDER)).max(SMALLEST_SQUARE);
    let colors = code.to_colors();
    let side = (width + 2 * BORDER) * square;
    Some(GrayImage::from_fn(side, side, |x, y| {
        let inside = |p: u32| (p / square).checked_sub(BORDER).filter(|p| *p < width);
        let dark = match (inside(x), inside(y)) {
            (Some(col), Some(row)) => colors[(row * width + col) as usize] == Color::Dark,
            _ => false,
        };
        Luma([if dark { 0 } else { 255 }])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::read_codes;

    fn round_trip(text: &str, correction: Correction, size: u32) {
        let img = draw(text, correction, size).unwrap();
        assert_eq!(read_codes(&image::DynamicImage::ImageLuma8(img)), [text]);
    }

    #[test]
    fn what_is_drawn_reads_back() {
        for correction in [Correction::Low, Correction::Medium, Correction::Quartile, Correction::High] {
            round_trip("https://clipboard.cat", correction, 512);
        }
        round_trip("héllo 日本語 🎉", Correction::Medium, 1024);
        round_trip("WIFI:T:WPA;S:my network;P:pass\\;word;;", Correction::Medium, 1024);
        round_trip("two\nlines\tand a tab", Correction::Medium, 1024);
        round_trip("0123456789", Correction::Medium, 512);
    }

    #[test]
    fn stays_within_the_size_asked_for() {
        for size in [512, 1024, 2048] {
            let side = draw("https://clipboard.cat", Correction::Medium, size).unwrap().width();
            assert!(side <= size && side > size * 3 / 4, "{side} for {size}");
        }
    }

    #[test]
    fn long_text_gives_up_correction_before_it_gives_up() {
        // 2,953 bytes fit only at the lowest level.
        let longest = "lorem ipsum ".repeat(300)[..2953].to_string();
        assert!(fits(&longest));
        round_trip(&longest, Correction::High, 512);
        let over = format!("{longest}x");
        assert!(!fits(&over));
        assert!(draw(&over, Correction::Low, 1024).is_none());
        assert!(!fits(""));
    }
}
