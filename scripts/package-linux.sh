#!/usr/bin/env bash
set -euo pipefail
umask 022

cd "$(dirname "$0")/.."
if [[ $# != 2 || ! "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Usage: package-linux.sh VERSION PATH_TO_RELEASE_BINARY" >&2
    exit 1
fi
if [[ "$(uname -s)-$(uname -m)" != Linux-x86_64 ]]; then
    echo "The Linux release currently supports x86-64." >&2
    exit 1
fi
version=$1
binary=$2
test -x "$binary"
output=dist/linux
mkdir -p "$output"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

install_docs() {
    local destination=$1
    install -d "$destination/assets" "$destination/docs/images" "$destination/android"
    install -m 644 README.md "$destination/README.md"
    install -m 644 assets/soletrando-1024.png "$destination/assets/"
    install -m 644 docs/*.md "$destination/docs/"
    install -m 644 docs/images/*.webp "$destination/docs/images/"
    install -m 644 android/README.md "$destination/android/README.md"
}

package="$work/deb"
install -d "$package/DEBIAN" "$package/usr/bin" \
    "$package/usr/share/applications" "$package/usr/share/icons/hicolor/scalable/apps" \
    "$package/usr/share/soletrando" "$package/usr/share/doc/soletrando"
install -m 755 "$binary" "$package/usr/bin/soletrando"
install -m 644 assets/soletrando.svg "$package/usr/share/icons/hicolor/scalable/apps/dev.soletrando.desktop.svg"
install -m 644 scripts/gnome-right-ctrl.py "$package/usr/share/soletrando/gnome-right-ctrl.py"
install_docs "$package/usr/share/doc/soletrando"

cat > "$package/DEBIAN/control" <<CONTROL
Package: soletrando
Version: $version
Architecture: amd64
Maintainer: Soletrando <noreply@iii.dev>
Homepage: https://github.com/guibeira/soletrando
Depends: libc6 (>= 2.36), libgcc-s1, libfontconfig1, libfreetype6, libxcb1, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0, libvulkan1, libegl1, libgl1, libwayland-client0, pipewire-bin, xdg-desktop-portal, iproute2
Recommends: ibus, python3, xkb-data
Description: Soletrando voice dictation desktop client
 A native dictation client for iii and Voice. Connect to an existing
 speech engine or set one up on your computer, and dictate into apps.
CONTROL
cat > "$package/usr/share/applications/dev.soletrando.desktop.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Soletrando
Comment=Voice dictation through iii and Voice
Exec=/usr/bin/soletrando
Icon=dev.soletrando.desktop
Terminal=false
Categories=Utility;Accessibility;
DESKTOP

deb="$output/Soletrando-$version-linux-amd64.deb"
dpkg-deb --build --root-owner-group "$package" "$deb"

bundle="$work/Soletrando"
mkdir "$bundle"
install -m 755 "$binary" "$bundle/soletrando"
install -m 644 assets/soletrando.svg scripts/gnome-right-ctrl.py "$bundle/"
install_docs "$bundle"
cat > "$bundle/INSTALL.txt" <<'INSTALL'
Linux x86-64, glibc 2.36 or newer.

Extract this archive, then run ./soletrando from a graphical session.
The desktop client needs PipeWire's pw-dump and pw-record, fontconfig,
xkbcommon, XCB, Vulkan/EGL, and the desktop portal. Network QR discovery
uses iproute2. IBus is recommended for insertion into other applications.
On Debian 12 or a compatible Ubuntu system, the .deb is an alternative
that lets the package manager install the required dependencies.
INSTALL
archive="$output/Soletrando-$version-linux-x86_64.tar.gz"
tar -czf "$archive" -C "$work" Soletrando
printf '%s\n' "$deb" "$archive"
