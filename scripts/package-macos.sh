#!/usr/bin/env bash
set -euo pipefail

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
mkdir -p "$app/Contents/MacOS"
install -m 755 "$binary" "$app/Contents/MacOS/soletrando"
install -m 644 packaging/macos/Info.plist "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign "${SOLETRANDO_CODESIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"
ditto -c -k --sequesterRsrc --keepParent "$app" "$archive"
printf '%s\n' "$app" "$archive"
