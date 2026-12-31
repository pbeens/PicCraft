#!/usr/bin/env bash
# Builds a universal (Apple Silicon + Intel) PicCraft.app and a distributable DMG.
#
# Usage:   scripts/package-macos.sh
# Output:  releases/<version>-beta.<N>/PicCraft-<version>-macos.dmg  (+ .sha256)
#          Set OUT_DIR to write somewhere else, for example for a test build.
#
# Requirements: macOS, Python 3, Rust with targets aarch64-apple-darwin and x86_64-apple-darwin
#   (rustup target add aarch64-apple-darwin x86_64-apple-darwin).
#
# Signing: uses the "Developer ID Application" certificate in the keychain (or the identity in
# SIGN_IDENTITY), then notarizes and staples the DMG with the notarytool keychain profile in
# NOTARY_PROFILE (default "notary"; create it with `xcrun notarytool store-credentials notary`).
# With no certificate, or with SIGN_IDENTITY=-, the build is ad-hoc signed and NOT notarized, and
# needs the one-time "Open Anyway" step on first launch.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_DIR="$ROOT/app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$APP_DIR/Cargo.toml" | head -1)"
BETA="$(echo "$VERSION" | cut -d. -f2)"
OUT_DIR="${OUT_DIR:-$ROOT/releases/$VERSION-beta.$BETA}"
WORK="$ROOT/app/target/macos-package"
APP="$WORK/PicCraft.app"
DMG_NAME="PicCraft-$VERSION-macos.dmg"
VOLNAME="PicCraft $VERSION"
ENTITLEMENTS="$ROOT/scripts/macos-entitlements.plist"
NOTARY_PROFILE="${NOTARY_PROFILE:-notary}"

if [[ -z "${SIGN_IDENTITY:-}" ]]; then
  SIGN_IDENTITY="$(security find-identity -v -p codesigning \
    | awk -F'"' '/Developer ID Application:/ && !found { print $2; found = 1 }')"
fi
SIGN_IDENTITY="${SIGN_IDENTITY:--}"

if [[ "$SIGN_IDENTITY" == "-" ]]; then
  echo "==> WARNING: no Developer ID in use; this build will be ad-hoc signed and not notarized"
else
  echo "==> Signing identity: $SIGN_IDENTITY"
  echo "==> Checking notarization login ($NOTARY_PROFILE)"
  xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" >/dev/null
fi

# A signed, notarized build is a release. Any other build shows its compile time in the app.
if [[ "$SIGN_IDENTITY" == "-" ]]; then
  export PICCRAFT_BUILD_TIME="${PICCRAFT_BUILD_TIME:-$(date +%Y-%m-%dT%H:%M)}"
else
  export PICCRAFT_RELEASE=1
fi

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
  <!-- Lets Finder open photos with PicCraft. "Alternate" never takes over from the current app. -->
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Photo</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array>
        <string>public.jpeg</string>
        <string>public.png</string>
        <string>com.compuserve.gif</string>
        <string>com.microsoft.bmp</string>
        <string>public.tiff</string>
        <string>org.webmproject.webp</string>
        <string>com.truevision.tga-image</string>
        <string>public.heic</string>
        <string>public.heif</string>
      </array>
    </dict>
  </array>
  <key>NSAppleEventsUsageDescription</key><string>PicCraft asks Finder to show the Get Info window for a photo.</string>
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
if [[ "$SIGN_IDENTITY" == "-" ]]; then
  codesign --force --sign - "$APP"
else
  codesign --force --options runtime --timestamp --entitlements "$ENTITLEMENTS" \
    --sign "$SIGN_IDENTITY" "$APP"
fi
codesign --verify --deep --strict "$APP"

echo "==> Creating DMG"
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
DMG="$WORK/$DMG_NAME"
hdiutil create -volname "$VOLNAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null

if [[ "$SIGN_IDENTITY" != "-" ]]; then
  echo "==> Signing DMG"
  codesign --force --timestamp --sign "$SIGN_IDENTITY" "$DMG"

  echo "==> Notarizing (usually a few minutes)"
  NOTARY_LOG="$WORK/notary.txt"
  xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait | tee "$NOTARY_LOG"
  if ! grep -q "status: Accepted" "$NOTARY_LOG"; then
    SUBMISSION_ID="$(awk '$1 == "id:" && !found { print $2; found = 1 }' "$NOTARY_LOG")"
    echo "==> ERROR: Apple did not accept the DMG. Its report:" >&2
    xcrun notarytool log "$SUBMISSION_ID" --keychain-profile "$NOTARY_PROFILE" >&2
    exit 1
  fi

  echo "==> Stapling and verifying"
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
  spctl -a -t open --context context:primary-signature -v "$DMG"
fi

# Only a finished DMG replaces the one in the release folder. The checksum must come after
# stapling, which changes the file.
mkdir -p "$OUT_DIR"
mv -f "$DMG" "$OUT_DIR/$DMG_NAME"
( cd "$OUT_DIR" && shasum -a 256 "$DMG_NAME" | tee "$DMG_NAME.sha256" )
echo "==> Done: $OUT_DIR/$DMG_NAME"
