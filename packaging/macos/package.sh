#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
VERSION=${VERSION:-0.2.0}
APP_VERSION=${VERSION#v}
BUILD_VERSION=${APP_VERSION%%-*}
BINARY=${BINARY:-"$ROOT/target/release/plugbay"}
OUTPUT_DIR=${OUTPUT_DIR:-"$ROOT/dist"}
APP="$OUTPUT_DIR/Plugbay.app"

if [ ! -x "$BINARY" ]; then
    printf 'Release executable not found or not executable: %s\n' "$BINARY" >&2
    exit 1
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$BINARY" "$APP/Contents/MacOS/plugbay"
install -m 644 "$ROOT/packaging/macos/Info.plist" "$APP/Contents/Info.plist"
install -m 644 "$ROOT/packaging/macos/Plugbay.icns" "$APP/Contents/Resources/Plugbay.icns"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $APP_VERSION" "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $BUILD_VERSION" "$APP/Contents/Info.plist"
install -m 644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
"$ROOT/packaging/macos/build-native.sh"
mkdir -p "$APP/Contents/Helpers"
ditto "$ROOT/target/macos-bundle/PlugbayMenuBar.app" "$APP/Contents/Helpers/PlugbayMenuBar.app"
ditto "$ROOT/target/macos-bundle/PlugbayAudio.driver" "$APP/Contents/Resources/PlugbayAudio.driver"
install -m 755 "$ROOT/packaging/macos/install-audio-driver.sh" "$APP/Contents/Resources/install-audio-driver.sh"
install -m 644 "$ROOT/MACOS_CODEC_ENGINE.md" "$APP/Contents/Resources/MACOS_CODEC_ENGINE.md"
# Full corresponding sources and licenses travel with the offline app artifact.
tar -C "$ROOT/platform/macos" -czf "$APP/Contents/Resources/CodecEngineSources.tar.gz" Package.swift Sources Tests Vendor UPSTREAM.md
codesign --force --sign - "$APP/Contents/Helpers/PlugbayMenuBar.app"
codesign --force --sign - "$APP/Contents/Resources/PlugbayAudio.driver"
codesign --force --sign - "$APP"
xattr -cr "$APP"

if [ "${APP_ONLY:-0}" = 1 ]; then
    printf 'Created signed macOS app bundle in %s\n' "$APP"
    exit 0
fi

mkdir -p "$OUTPUT_DIR"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUTPUT_DIR/Plugbay-$VERSION-macos-aarch64.zip"
hdiutil create -fs HFS+ -volname "Plugbay $VERSION" -srcfolder "$APP" -ov -format UDZO "$OUTPUT_DIR/Plugbay-$VERSION-macos-aarch64.dmg"
tar -C "$OUTPUT_DIR" -czf "$OUTPUT_DIR/Plugbay-$VERSION-macos-aarch64.tar.gz" Plugbay.app
printf 'Created macOS app bundle and archives in %s\n' "$OUTPUT_DIR"
