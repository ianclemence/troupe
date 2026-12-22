#!/usr/bin/env sh
# Build, test and package troupe for Linux.
#
# Runs the test suite, builds the release binaries, and writes the .deb and the
# .tar.gz into dist/. Run on an x86_64 Linux machine.
#
# Usage:  ./scripts/release-linux.sh
set -eu

repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [ -z "$version" ]; then
    echo "could not read the version from Cargo.toml" >&2
    exit 1
fi

echo "==> troupe $version for linux x86_64"
cargo test --workspace --no-fail-fast
cargo build --release -p troupe-cli -p troupe-app
target/release/troupe --version | grep -q "$version"
sh scripts/package-linux.sh
sha256sum dist/troupe_*_amd64.deb dist/troupe-*-linux-x86_64.tar.gz > dist/SHA256SUMS.linux.txt
cat dist/SHA256SUMS.linux.txt
