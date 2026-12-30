#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
ARCH=${1:-$(uname -m)}
case "$ARCH" in
    x86_64|aarch64) ;;
    *) printf 'Unsupported Linux archive architecture: %s\n' "$ARCH" >&2; exit 2 ;;
esac
VERSION=${VERSION:-0.2.0}
BINARY=${BINARY:-"$ROOT/target/release/plugbay"}
OUTPUT_DIR=${OUTPUT_DIR:-"$ROOT/dist"}
NAME="Plugbay-$VERSION-linux-$ARCH"
STAGE=$(mktemp -d "${TMPDIR:-/tmp}/plugbay-package.XXXXXX")
trap 'rm -rf "$STAGE"' EXIT HUP INT TERM
PACKAGE="$STAGE/$NAME"

if [ ! -x "$BINARY" ]; then
    printf 'Release executable not found or not executable: %s\n' "$BINARY" >&2
    exit 1
fi

mkdir -p "$PACKAGE/bin" \
    "$PACKAGE/share/applications" \
    "$PACKAGE/share/icons/hicolor/scalable/apps" \
    "$PACKAGE/share/doc/plugbay"
install -m 755 "$BINARY" "$PACKAGE/bin/plugbay"
install -m 644 "$ROOT/packaging/linux/plugbay.desktop" "$PACKAGE/share/applications/plugbay.desktop"
install -m 644 "$ROOT/packaging/linux/plugbay.svg" "$PACKAGE/share/icons/hicolor/scalable/apps/plugbay.svg"
install -m 755 "$ROOT/packaging/linux/install.sh" "$PACKAGE/install.sh"
install -m 644 "$ROOT/README.md" "$PACKAGE/share/doc/plugbay/README.md"
install -m 644 "$ROOT/README.ru.md" "$PACKAGE/share/doc/plugbay/README.ru.md"
mkdir -p "$PACKAGE/share/doc/plugbay/docs/screenshots"
install -m 644 "$ROOT"/docs/screenshots/*.webp "$ROOT"/docs/screenshots/*.png "$PACKAGE/share/doc/plugbay/docs/screenshots/"
install -m 644 "$ROOT"/docs/*.md "$PACKAGE/share/doc/plugbay/docs/"
install -m 644 "$ROOT/LICENSE" "$PACKAGE/share/doc/plugbay/LICENSE"
install -m 644 "$ROOT/examples/bloodsnow.toml" "$PACKAGE/share/doc/plugbay/bloodsnow.toml"

mkdir -p "$OUTPUT_DIR"
tar -C "$STAGE" -czf "$OUTPUT_DIR/$NAME.tar.gz" "$NAME"
printf 'Created %s\n' "$OUTPUT_DIR/$NAME.tar.gz"
