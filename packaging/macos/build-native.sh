#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
if [ -z "${DEVELOPER_DIR:-}" ] && [ -d /Applications/Xcode.app/Contents/Developer ]; then
    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
    export DEVELOPER_DIR
fi
swift build --configuration release --package-path "$ROOT/platform/macos" --scratch-path "$ROOT/target/macos-native"
BIN_DIR=$(swift build --configuration release --package-path "$ROOT/platform/macos" --scratch-path "$ROOT/target/macos-native" --show-bin-path)
NATIVE="$ROOT/target/macos-bundle"
HELPER="$NATIVE/PlugbayMenuBar.app"
DRIVER="$NATIVE/PlugbayAudio.driver"
mkdir -p "$HELPER/Contents/MacOS" "$DRIVER/Contents/MacOS"
install -m 755 "$BIN_DIR/PlugbayMenuBar" "$HELPER/Contents/MacOS/PlugbayMenuBar"
install -m 644 "$ROOT/packaging/macos/MenuBar-Info.plist" "$HELPER/Contents/Info.plist"
install -m 644 "$ROOT/platform/macos/Vendor/BlueBloom/Driver/Info.plist" "$DRIVER/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleExecutable PlugbayAudio' "$DRIVER/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleIdentifier local.plugbay.audio.driver' "$DRIVER/Contents/Info.plist"
/usr/libexec/PlistBuddy -c 'Set :CFBundleName PlugbayAudio' "$DRIVER/Contents/Info.plist"
xcrun clang -arch arm64 -mmacosx-version-min=14.2 -O2 -std=c11 -bundle \
    "$ROOT/platform/macos/Vendor/BlueBloom/Driver/BlueBloomDevice.c" \
    -framework CoreAudio -framework CoreFoundation -o "$DRIVER/Contents/MacOS/PlugbayAudio"
codesign --force --sign - "$HELPER"
codesign --force --sign - "$DRIVER"
printf 'Built native components in %s\n' "$NATIVE"
