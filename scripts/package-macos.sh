#!/usr/bin/env bash
# Builds a universal (Apple Silicon + Intel) PicCraft.app and a distributable DMG.
#
# Usage:   scripts/package-macos.sh
# Output:  releases/<version>/PicCraft-<version>-macos.dmg  (+ .sha256)
#          Set OUT_DIR to write somewhere else, for example for a test build.
#
# Requirements: macOS, Python 3, Rust with targets aarch64-apple-darwin and x86_64-apple-darwin
#   (rustup target add aarch64-apple-darwin x86_64-apple-darwin).
#
# Signing: if the environment variable SIGN_IDENTITY is set (a "Developer ID Application: ..."
# identity) the app is signed with it and the hardened runtime; otherwise it is ad-hoc signed.
# Ad-hoc signed builds are NOT notarized and need the one-time "Open Anyway" step on first launch.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_DIR="$ROOT/app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$APP_DIR/Cargo.toml" | head -1)"
OUT_DIR="${OUT_DIR:-$ROOT/releases/$VERSION}"
WORK="$ROOT/app/target/macos-package"
APP="$WORK/PicCraft.app"
DMG_NAME="PicCraft-$VERSION-macos.dmg"
VOLNAME="PicCraft $VERSION"

echo "==> Checking third-party notices"
python3 "$ROOT/scripts/third_party_notices.py" --check

echo "==> Building release binaries (version $VERSION)"
cargo build --release --manifest-path "$APP_DIR/Cargo.toml" --target aarch64-apple-darwin
cargo build --release --manifest-path "$APP_DIR/Cargo.toml" --target x86_64-apple-darwin

rm -rf "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> Creating universal binary"
lipo -create \
  "$APP_DIR/target/aarch64-apple-darwin/release/piccraft" \
  "$APP_DIR/target/x86_64-apple-darwin/release/piccraft" \
  -output "$APP/Contents/MacOS/piccraft"

echo "==> Generating AppIcon.icns"
ICONSET="$WORK/AppIcon.iconset"
SRC_ICON="$APP_DIR/assets/icons/piccraft-icon.png"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z $size $size "$SRC_ICON" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  sips -z $((size*2)) $((size*2)) "$SRC_ICON" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>PicCraft</string>
  <key>CFBundleDisplayName</key><string>PicCraft</string>
  <key>CFBundleIdentifier</key><string>io.github.pbeens.piccraft</string>
  <key>CFBundleExecutable</key><string>piccraft</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION%%-*}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.photography</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>MIT License</string>
</dict>
</plist>
PLIST

echo "==> Adding licence notices"
cp "$ROOT/THIRD-PARTY-NOTICES.txt" \
  "$APP_DIR/target/notices/RUST-STANDARD-LIBRARY-COPYRIGHT.html" \
  "$APP/Contents/Resources/"
cp "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE.txt"

echo "==> Signing"
if [[ -n "${SIGN_IDENTITY:-}" ]]; then
  codesign --force --deep --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP"
else
  codesign --force --deep --sign - "$APP"
fi
codesign --verify --deep --strict "$APP"

echo "==> Creating DMG"
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
mkdir -p "$OUT_DIR"
rm -f "$OUT_DIR/$DMG_NAME"
hdiutil create -volname "$VOLNAME" -srcfolder "$STAGE" -ov -format UDZO "$OUT_DIR/$DMG_NAME" >/dev/null
( cd "$OUT_DIR" && shasum -a 256 "$DMG_NAME" | tee "$DMG_NAME.sha256" )
echo "==> Done: $OUT_DIR/$DMG_NAME"
