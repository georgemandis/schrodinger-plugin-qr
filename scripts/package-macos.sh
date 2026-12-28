#!/bin/sh
# Build the plugin and stage it for install: dist/qr/{plugin.json,lib/}.
set -eu
cd "$(dirname "$0")/.."

cargo build --release

OUT=dist/qr
LIB=libschrodinger_plugin_qr.dylib
rm -rf "$OUT"
mkdir -p "$OUT/lib"
cp plugin.json "$OUT/"
cp "target/release/$LIB" "$OUT/lib/"
# Ad hoc unless CODESIGN_IDENTITY names a certificate.
codesign --force --sign "${CODESIGN_IDENTITY:--}" "$OUT/lib/$LIB"
echo "Staged in $OUT"
echo "Install with:"
echo "  rsync -a --delete $OUT/ ~/.schrodinger/plugins/qr/"
