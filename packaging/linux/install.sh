#!/bin/sh
set -eu

PACKAGE_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

if [ "$#" -eq 2 ] && [ "$1" = "--prefix" ]; then
    PREFIX=$2
elif [ "$#" -eq 0 ]; then
    PREFIX=${PREFIX:-"${HOME:?HOME is not set}/.local"}
else
    printf 'Usage: %s [--prefix PATH]\n' "$0" >&2
    exit 2
fi

if [ ! -x "$PACKAGE_DIR/bin/plugbay" ]; then
    printf 'Package is missing bin/plugbay: %s\n' "$PACKAGE_DIR" >&2
    exit 1
fi

install -d "$PREFIX/bin" \
    "$PREFIX/share/applications" \
    "$PREFIX/share/icons/hicolor/scalable/apps" \
    "$PREFIX/share/doc/plugbay"
install -m 755 "$PACKAGE_DIR/bin/plugbay" "$PREFIX/bin/plugbay"
install -m 644 "$PACKAGE_DIR/share/applications/plugbay.desktop" "$PREFIX/share/applications/plugbay.desktop"
install -m 644 "$PACKAGE_DIR/share/icons/hicolor/scalable/apps/plugbay.svg" "$PREFIX/share/icons/hicolor/scalable/apps/plugbay.svg"
cp -R "$PACKAGE_DIR/share/doc/plugbay/." "$PREFIX/share/doc/plugbay/"

printf 'Installed Plugbay in %s\n' "$PREFIX"
printf 'Start it from your application menu or run: %s/bin/plugbay\n' "$PREFIX"
