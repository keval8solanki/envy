#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

ICON_SRC="assets/icon_export/Zntoc.png"
ICONSET_DIR="assets/AppIcon.iconset"
ICNS_OUT="assets/AppIcon.icns"
APP_DIR="dist/Envy.app"
DMG_STAGING_ROOT="dist/dmg_staging"
DMG_STAGING="$DMG_STAGING_ROOT/Envy"
DMG_OUT="dist/Envy.dmg"

echo "1. Building release binary..."
cargo build --release

echo "2. Generating AppIcon.icns..."
rm -rf "$ICONSET_DIR"
mkdir -p "$ICONSET_DIR"
sips -z 16 16     "$ICON_SRC" --out "$ICONSET_DIR/icon_16x16.png" >/dev/null
sips -z 32 32     "$ICON_SRC" --out "$ICONSET_DIR/icon_16x16@2x.png" >/dev/null
sips -z 32 32     "$ICON_SRC" --out "$ICONSET_DIR/icon_32x32.png" >/dev/null
sips -z 64 64     "$ICON_SRC" --out "$ICONSET_DIR/icon_32x32@2x.png" >/dev/null
sips -z 128 128   "$ICON_SRC" --out "$ICONSET_DIR/icon_128x128.png" >/dev/null
sips -z 256 256   "$ICON_SRC" --out "$ICONSET_DIR/icon_128x128@2x.png" >/dev/null
sips -z 256 256   "$ICON_SRC" --out "$ICONSET_DIR/icon_256x256.png" >/dev/null
sips -z 512 512   "$ICON_SRC" --out "$ICONSET_DIR/icon_256x256@2x.png" >/dev/null
sips -z 512 512   "$ICON_SRC" --out "$ICONSET_DIR/icon_512x512.png" >/dev/null
cp "$ICON_SRC"                   "$ICONSET_DIR/icon_512x512@2x.png"
iconutil -c icns "$ICONSET_DIR" -o "$ICNS_OUT"
rm -rf "$ICONSET_DIR"

echo "3. Assembling $APP_DIR..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"
cp target/release/envy "$APP_DIR/Contents/MacOS/envy"
cp macos/Info.plist "$APP_DIR/Contents/Info.plist"
cp "$ICNS_OUT" "$APP_DIR/Contents/Resources/AppIcon.icns"
codesign --force --deep --sign - "$APP_DIR"

echo "4. Creating $DMG_OUT..."
rm -rf "$DMG_STAGING_ROOT" "$DMG_OUT"
mkdir -p "$DMG_STAGING"
cp -R "$APP_DIR" "$DMG_STAGING/"
ln -s /Applications "$DMG_STAGING/Applications"
if diskutil image create from --help >/dev/null 2>&1; then
    if diskutil image create from --help 2>&1 | grep -q -- '--volumeName'; then
        diskutil image create from --volumeName "Envy" --format UDZO "$DMG_STAGING" "$DMG_OUT" >/dev/null
    else
        diskutil image create from --format UDZO "$DMG_STAGING" "$DMG_OUT" >/dev/null
    fi
else
    hdiutil create -volname "Envy" -srcfolder "$DMG_STAGING" -ov -format UDZO "$DMG_OUT" >/dev/null
fi
rm -rf "$DMG_STAGING_ROOT"

echo "Done:"
echo "  App bundle: $ROOT_DIR/$APP_DIR"
echo "  Installer:  $ROOT_DIR/$DMG_OUT"
