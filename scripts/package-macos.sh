#!/usr/bin/env bash
set -euo pipefail
umask 022

cd "$(dirname "$0")/.."
if [[ "$(uname -s)" != Darwin ]]; then
    echo "Run this script on macOS with the Xcode Command Line Tools." >&2
    exit 1
fi

case "$(uname -m)" in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) echo "Unsupported CPU architecture." >&2; exit 1 ;;
esac

export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --locked --release --target "$target"
binary="${CARGO_TARGET_DIR:-target}/$target/release/soletrando"
output="dist/$target"
app="$output/Soletrando.app"
archive="$output/Soletrando-$target.zip"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$binary" "$app/Contents/MacOS/soletrando"
install -m 644 packaging/macos/Info.plist "$app/Contents/Info.plist"
if [[ -n "${SOLETRANDO_RELEASE_VERSION:-}" ]]; then
    plutil -replace CFBundleShortVersionString -string "$SOLETRANDO_RELEASE_VERSION" "$app/Contents/Info.plist"
    plutil -replace CFBundleVersion -string "$SOLETRANDO_RELEASE_VERSION" "$app/Contents/Info.plist"
fi

icon_work=$(mktemp -d "${TMPDIR:-/tmp}/soletrando-icon.XXXXXXXX")
trap 'rm -rf "$icon_work"' EXIT
iconset="$icon_work/Soletrando.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/soletrando-1024.png \
        --out "$iconset/icon_${size}x${size}.png" >/dev/null
    retina=$((size * 2))
    sips -z "$retina" "$retina" assets/soletrando-1024.png \
        --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Soletrando.icns"

plutil -lint "$app/Contents/Info.plist"
identity="${SOLETRANDO_CODESIGN_IDENTITY:--}"
if [[ "$identity" == - ]]; then
    codesign --force --sign - "$app"
else
    codesign --force --sign "$identity" --options runtime --timestamp \
        --entitlements packaging/macos/Entitlements.plist "$app"
fi
codesign --verify --strict "$app"
ditto -c -k --sequesterRsrc --keepParent "$app" "$archive"
printf '%s\n' "$app" "$archive"
