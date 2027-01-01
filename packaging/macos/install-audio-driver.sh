#!/bin/sh
# Run explicitly with sudo after reviewing MACOS_CODEC_ENGINE.md. Does not restart coreaudiod.
set -eu
APP=${1:-/Applications/Plugbay.app}
SOURCE="$APP/Contents/Resources/PlugbayAudio.driver"
DEST=/Library/Audio/Plug-Ins/HAL/PlugbayAudio.driver
if [ "$(id -u)" -ne 0 ]; then
    printf 'Run explicitly with sudo; see MACOS_CODEC_ENGINE.md\n' >&2
    exit 1
fi
if [ ! -f "$SOURCE/Contents/MacOS/PlugbayAudio" ]; then
    printf 'Bundled PlugbayAudio.driver not found: %s\n' "$SOURCE" >&2
    exit 1
fi
if [ -e "$DEST" ]; then
    printf 'Driver already exists. Preserve it before updating: %s\n' "$DEST" >&2
    exit 1
fi
codesign --verify --strict "$SOURCE"
mkdir -p /Library/Audio/Plug-Ins/HAL
ditto "$SOURCE" "$DEST"
chown -R root:wheel "$DEST"
chmod -R go-w "$DEST"
printf 'Installed %s. Restart the Mac to load it.\n' "$DEST"
