#!/bin/sh
# Install troupe on Linux, per-user (no administrator rights).
#
#   ./scripts/install-linux.sh                 install from a release tarball in ./dist
#   ./scripts/install-linux.sh --uninstall     remove the program, keep your data
#   ./scripts/install-linux.sh --uninstall --purge  remove the program and your data
#
# Everything goes under ~/.local: bin/troupe, bin/troupe-app, share/applications,
# share/icons. Data stays in ${XDG_DATA_HOME:-$HOME/.local/share}/troupe
# (overridable with TROUPE_HOME) and is only removed with --purge.
set -eu

UNINSTALL=0
PURGE=0
for arg in "$@"; do
  case "$arg" in
    --uninstall) UNINSTALL=1 ;;
    --purge) PURGE=1 ;;
    -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown option: $arg" >&2; exit 2 ;;
  esac
done

repo=$(cd "$(dirname "$0")/.." && pwd)
prefix="${HOME}/.local"
data="${TROUPE_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/troupe}"

if [ "$UNINSTALL" = "1" ]; then
  rm -f "$prefix/bin/troupe" "$prefix/bin/troupe-app"
  rm -f "$prefix/share/applications/troupe.desktop"
  rm -f "$prefix/share/icons/hicolor/512x512/apps/troupe.png"
  update-desktop-database "$prefix/share/applications" 2>/dev/null || true
  if [ "$PURGE" = "1" ]; then
    rm -rf "$data"
    echo "Removed troupe and its data ($data)."
  else
    echo "Removed troupe. Your data stays in $data."
  fi
  exit 0
fi

tarfile=$(ls "$repo"/dist/troupe-*-linux-x86_64.tar.gz 2>/dev/null | head -n 1)
if [ -z "$tarfile" ]; then
  echo "No dist/troupe-*-linux-x86_64.tar.gz found. Build it first:" >&2
  echo "  cargo build --release -p troupe-cli -p troupe-app && sh scripts/package-linux.sh" >&2
  exit 1
fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tar -C "$tmp" -xzf "$tarfile"
root=$(find "$tmp" -maxdepth 1 -type d -name 'troupe-*' | head -n 1)
mkdir -p "$prefix/bin" "$prefix/share/applications" "$prefix/share/icons/hicolor/512x512/apps"
install -m 0755 "$root/bin/troupe" "$root/bin/troupe-app" "$prefix/bin/"
install -m 0644 "$root/share/applications/troupe.desktop" "$prefix/share/applications/troupe.desktop"
install -m 0644 "$root/share/icons/hicolor/512x512/apps/troupe.png" "$prefix/share/icons/hicolor/512x512/apps/troupe.png"
update-desktop-database "$prefix/share/applications" 2>/dev/null || true
echo "Installed troupe to $prefix/bin ($(basename "$tarfile"))."
case ":$PATH:" in
  *":$prefix/bin:"*) ;;
  *) echo "Add $prefix/bin to your PATH (e.g. in ~/.profile: export PATH=\"\$HOME/.local/bin:\$PATH\")." ;;
esac
