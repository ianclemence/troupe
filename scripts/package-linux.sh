#!/usr/bin/env sh
# Package the native troupe window for Linux: a .deb that `apt` installs with its
# dependencies, and a .tar.gz for everything else.
#
# Usage:  scripts/package-linux.sh
#
# Expects `cargo build --release -p troupe-app -p troupe-cli` to have run on an x86_64 Linux machine.
# Writes dist/troupe_<version>_amd64.deb and dist/troupe-<version>-linux-x86_64.tar.gz.
set -eu

repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ -x target/release/troupe-app ] || { echo "missing target/release/troupe-app: build it first" >&2; exit 1; }
[ -x target/release/troupe ] || { echo "missing target/release/troupe: build it first" >&2; exit 1; }
mkdir -p dist

desktop_entry() {
  cat <<DESKTOP
[Desktop Entry]
Type=Application
Name=troupe
GenericName=AI production studio
Comment=Personas, media, hooks, projects and a character-agnostic mini studio, each action approved and recorded
Exec=troupe-app %u
Icon=troupe
Terminal=false
Categories=AudioVideo;Video;
Keywords=ai;ugc;video;ffmpeg;agents;
StartupWMClass=troupe
DESKTOP
}

# ---------------------------------------------------------------- .deb
root="dist/deb/troupe_${version}_amd64"
rm -rf "$root"
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/icons/hicolor/512x512/apps" "$root/usr/share/doc/troupe"
install -m 0755 target/release/troupe target/release/troupe-app "$root/usr/bin/"
install -m 0644 crates/troupe-app/icons/icon.png "$root/usr/share/icons/hicolor/512x512/apps/troupe.png"
install -m 0644 LICENSE "$root/usr/share/doc/troupe/copyright"
desktop_entry > "$root/usr/share/applications/troupe.desktop"
chmod 0644 "$root/usr/share/applications/troupe.desktop"

size=$(du -sk "$root/usr" | cut -f1)
cat > "$root/DEBIAN/control" <<CONTROL
Package: troupe
Version: ${version}
Architecture: amd64
Maintainer: Ian Clemence <batricupid@gmail.com>
Installed-Size: ${size}
Section: video
Priority: optional
Homepage: https://github.com/ianclemence/troupe
Depends: libgtk-3-0, libwebkit2gtk-4.1-0, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libxcb1, libfontconfig1
Description: AI production studio
 troupe is an AI UGC and microdrama studio: personas, media generation over
 OpenRouter, hook formats, projects and series, the character-agnostic mini
 studio, a browser agent and ffmpeg rendering, behind one approved capability
 registry. This package is the native window (troupe-app) and the command line
 (troupe).
CONTROL
dpkg-deb --build --root-owner-group "$root" "dist/troupe_${version}_amd64.deb"

# ------------------------------------------------------------- .tar.gz
tree="dist/tar/troupe-${version}-linux-x86_64"
rm -rf "$tree"
mkdir -p "$tree/bin" "$tree/share/applications" "$tree/share/icons/hicolor/512x512/apps"
install -m 0755 target/release/troupe target/release/troupe-app "$tree/bin/"
install -m 0644 crates/troupe-app/icons/icon.png "$tree/share/icons/hicolor/512x512/apps/troupe.png"
desktop_entry > "$tree/share/applications/troupe.desktop"
install -m 0644 LICENSE README.md "$tree/"
cat > "$tree/INSTALL.txt" <<TEXT
troupe ${version} for Linux (x86_64)

Per-user install (no root):
  mkdir -p ~/.local && cp -r bin share ~/.local/
  update-desktop-database ~/.local/share/applications 2>/dev/null || true
  # make sure ~/.local/bin is on your PATH, then run:  troupe-app

The window needs a system WebKitGTK web view (libwebkit2gtk-4.1-0 on Debian/Ubuntu) and
these libraries: libxkbcommon(-x11), libwayland-client, libxcb, fontconfig. The command
line (troupe) needs none of them; generation needs OPENROUTER_API_KEY and rendering
needs ffmpeg on PATH.
TEXT
tar -C dist/tar -czf "dist/troupe-${version}-linux-x86_64.tar.gz" "troupe-${version}-linux-x86_64"

echo "wrote dist/troupe_${version}_amd64.deb and dist/troupe-${version}-linux-x86_64.tar.gz"
