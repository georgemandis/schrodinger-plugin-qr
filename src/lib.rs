//! Schrödinger "QR Code" plugin.
//!
//!   Text in QR code   an image holding a QR code pastes as the link or text
//!                     inside it
//!   As QR code        text pastes as a QR code, a PNG image
//!
//! Each format is offered only where it can work: the first when a code was
//! actually found in the image, the second when the text fits in one.
//! Nothing leaves the machine; both directions are computed here.

use schrodinger_plugin_sdk::prelude::*;
use schrodinger_plugin_sdk::schrodinger_plugin;
use std::path::{Path, PathBuf};

mod make;
mod read;

use make::Correction;

#[derive(Default)]
pub struct QrPlugin;

const TEXT_FORMATS: &[&str] =
    &["public.utf8-plain-text", "NSStringPboardType", "text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "CF_UNICODETEXT"];
/// Copied files carry their names as text; that is not the clip's content.
const FILE_FORMATS: &[&str] = &["public.file-url", "NSFilenamesPboardType", "text/uri-list", "CF_HDROP"];
const PICTURE_FORMATS: &[&str] = &[
    "public.png", "PNG", "image/png", "public.jpeg", "public.jpg", "image/jpeg", "JFIF", "public.tiff", "image/tiff", "CF_DIB",
];
const PICTURE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "gif", "bmp", "webp"];
/// Larger files are left alone; decoding them would hold up the picker.
const MAX_FILE_BYTES: u64 = 60 * 1024 * 1024;

fn has_any(formats: &[String], names: &[&str]) -> bool {
    formats.iter().any(|f| names.iter().any(|n| f.eq_ignore_ascii_case(n)))
}

/// The first of `names` the clip has, and its bytes. Formats are asked for by
/// the clip's own spelling.
fn read_any(entry: &ClipEntry, names: &[&'static str]) -> Option<(&'static str, Vec<u8>)> {
    names.iter().find_map(|name| {
        let own = entry.meta.formats.iter().find(|f| f.eq_ignore_ascii_case(name))?;
        let bytes = entry.read_format(own).ok()?;
        (!bytes.is_empty()).then_some((*name, bytes))
    })
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

// --- input: text ----------------------------------------------------------------

/// The text to put in a code. Blank space around it is dropped: it is usually
/// an accident of copying, and a link with a line break after it can fail to
/// open when scanned.
fn copied_text(entry: &ClipEntry) -> Option<String> {
    if has_any(&entry.meta.formats, FILE_FORMATS) {
        return None;
    }
    let (name, bytes) = read_any(entry, TEXT_FORMATS)?;
    let text = if name == "CF_UNICODETEXT" { utf16(&bytes) } else { String::from_utf8(bytes).ok()? };
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then(|| text.to_string())
}

// --- input: pictures --------------------------------------------------------------

fn path_from_file_url(url: &str) -> Option<PathBuf> {
    let rest = url.trim().trim_end_matches('\0').strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

/// Every file a clip refers to. macOS lists them all in
/// `NSFilenamesPboardType`; `public.file-url` holds only the first.
fn copied_paths(entry: &ClipEntry) -> Vec<PathBuf> {
    if let Some((_, bytes)) = read_any(entry, &["NSFilenamesPboardType"]) {
        if let Ok(plist::Value::Array(items)) = plist::Value::from_reader(std::io::Cursor::new(&bytes)) {
            let paths: Vec<PathBuf> = items.iter().filter_map(|v| v.as_string()).map(PathBuf::from).collect();
            if !paths.is_empty() {
                return paths;
            }
        }
    }
    if let Some((_, bytes)) = read_any(entry, &["text/uri-list"]) {
        return String::from_utf8_lossy(&bytes).lines().filter_map(path_from_file_url).collect();
    }
    if let Some((_, bytes)) = read_any(entry, &["CF_HDROP"]) {
        let Some(offset) = bytes.first_chunk::<4>().map(|b| u32::from_le_bytes(*b) as usize) else { return Vec::new() };
        let names = utf16(bytes.get(offset..).unwrap_or_default());
        return names.split('\0').take_while(|s| !s.is_empty()).map(PathBuf::from).collect();
    }
    read_any(entry, &["public.file-url"]).and_then(|(_, b)| path_from_file_url(&String::from_utf8_lossy(&b))).into_iter().collect()
}

fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| PICTURE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The picture on the clipboard, or the one image file that was copied.
fn copied_picture(entry: &ClipEntry) -> Option<image::DynamicImage> {
    if has_any(&entry.meta.formats, FILE_FORMATS) {
        let paths = copied_paths(entry);
        let [path] = paths.as_slice() else { return None };
        let meta = std::fs::metadata(path).ok()?;
        if !is_picture(path) || !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            return None;
        }
        return image::load_from_memory(&std::fs::read(path).ok()?).ok();
    }
    let (name, bytes) = read_any(entry, PICTURE_FORMATS)?;
    if name == "CF_DIB" {
        // Windows' own form: a BMP file without its file header.
        let decoder = image::codecs::bmp::BmpDecoder::new_without_file_header(std::io::Cursor::new(bytes)).ok()?;
        return image::DynamicImage::from_decoder(decoder).ok();
    }
    image::load_from_memory(&bytes).ok()
}

// --- output ---------------------------------------------------------------------

/// The names the app itself uses for text and PNG on this system, so that the
/// picker can preview the result.
fn text_output(text: &str) -> Output {
    if cfg!(target_os = "windows") {
        let bytes = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        return Output::new("CF_UNICODETEXT").data(bytes);
    }
    let format = if cfg!(target_os = "macos") { "public.utf8-plain-text" } else { "UTF8_STRING" };
    Output::new(format).data(text.as_bytes().to_vec())
}

fn png_output(img: image::GrayImage) -> Result<Output, PluginError> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| PluginError(format!("could not write PNG: {e}")))?;
    let format = if cfg!(target_os = "macos") {
        "public.png"
    } else if cfg!(target_os = "windows") {
        "PNG"
    } else {
        "image/png"
    };
    Ok(Output::new(format).data(out.into_inner()))
}

fn settings(config: &serde_json::Value) -> (Correction, u32) {
    let get = |key: &str| config.get(key).and_then(|v| v.as_str());
    let correction = match get("correction") {
        Some("Low") => Correction::Low,
        Some("Quartile") => Correction::Quartile,
        Some("High") => Correction::High,
        _ => Correction::Medium,
    };
    (correction, get("size").and_then(|s| s.parse().ok()).unwrap_or(1024))
}

// What `analyze` leaves for the questions that follow.
const CODES: &str = "codes";
const FITS: &str = "fits";

impl NativePlugin for QrPlugin {
    fn analyze(&self, entry: &ClipEntry) -> Result<AnalysisData, PluginError> {
        let mut data = AnalysisData::new();
        // A clip can be both, such as a picture copied with its caption.
        let codes = copied_picture(entry).map(|img| read::read_codes(&img)).unwrap_or_default();
        if !codes.is_empty() {
            data = data.set(CODES, codes);
        }
        if copied_text(entry).is_some_and(|text| make::fits(&text)) {
            data = data.set(FITS, true);
        }
        Ok(data)
    }

    fn applies_to(&self, entry: &ClipEntry) -> bool {
        entry.analysis().has(CODES) || entry.analysis().has(FITS)
    }

    fn applies_to_mode(&self, entry: &ClipEntry, mode: &str) -> bool {
        entry.analysis().has(if mode == "make" { FITS } else { CODES })
    }

    fn apply(&self, entry: &ClipEntry, mode: Option<&str>) -> Result<Vec<Output>, PluginError> {
        if mode == Some("make") {
            let text = copied_text(entry).ok_or("this clip has no text")?;
            let (correction, size) = settings(&entry.config());
            let img = make::draw(&text, correction, size).ok_or("This text is too long for a QR code")?;
            return Ok(vec![png_output(img)?]);
        }
        let codes = match entry.analysis().get_cloned::<Vec<String>>(CODES) {
            Some(codes) => codes,
            None => copied_picture(entry).map(|img| read::read_codes(&img)).unwrap_or_default(),
        };
        if codes.is_empty() {
            return Err(PluginError::from("No QR code found in this image"));
        }
        // Several codes paste one per line.
        Ok(vec![text_output(&codes.join("\n"))])
    }
}

schrodinger_plugin!(QrPlugin);
