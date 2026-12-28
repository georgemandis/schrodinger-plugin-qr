# QR Code Plugin for Schrödinger

Reads QR codes and makes them.

- **Text in QR code**: copy an image with a QR code in it, paste the link or text the code holds. If the image has several codes, each goes on its own line, top to bottom.
- **As QR code**: copy a link or any text, paste a QR code of it as a PNG.

Each format is offered only where it works: the first when a code was actually found in the image, the second when the text fits in one. The picker previews both, so you can see where a code leads before pasting it. Nothing leaves your machine.

Reading works on an image on the clipboard (a screenshot, an image copied from a web page) and on a single image file copied in Finder or Explorer: PNG, JPEG, TIFF, GIF, BMP and WebP. It handles small codes in large screenshots, light-on-dark codes, low contrast, and photos taken at an angle.

## Settings

- **QR code size**: 512, 1024 (default) or 2048 pixels wide, at most
- **Error correction**: Low, Medium (default), Quartile or High. Higher levels survive more damage, or a logo on top, but make a denser code. Lowered automatically when the text would not fit.

## Limits

- A QR code holds 2,953 bytes of text at most (more if it is only digits or capitals). Longer clips are not offered as a code. Phones struggle with codes well before that limit, so short text works best.
- Blank space before and after the text is left out of the code.
- HEIC photos are not read.
- QR codes only, no other barcodes.

## Installation

Install from the Schrödinger Plugin Manager (Settings → Plugins → Browse). Requires Schrödinger 0.2 or later.

## Building

```sh
cargo test
sh scripts/package-macos.sh   # builds, then stages dist/qr/ ready to install
```

Tagging `v*` builds the plugin for macOS (Apple silicon), Linux and Windows and attaches the archives to a release.

## License

MIT. Reads with [rxing](https://github.com/rxing-core/rxing) (Apache-2.0) and [rqrr](https://github.com/WanzenBug/rqrr) (MIT or Apache-2.0), and draws with [qrcode](https://github.com/kennytm/qrcode-rust) (MIT or Apache-2.0).
