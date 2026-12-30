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
codesign --force --sign - "$APP"
xattr -cr "$APP"

mkdir -p "$OUTPUT_DIR"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUTPUT_DIR/Plugbay-$VERSION-macos-aarch64.zip"
hdiutil create -volname "Plugbay $VERSION" -srcfolder "$APP" -ov -format UDZO "$OUTPUT_DIR/Plugbay-$VERSION-macos-aarch64.dmg"
tar -C "$OUTPUT_DIR" -czf "$OUTPUT_DIR/Plugbay-$VERSION-macos-aarch64.tar.gz" Plugbay.app
printf 'Created macOS app bundle and archives in %s\n' "$OUTPUT_DIR"
