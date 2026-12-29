#!/usr/bin/env bash
# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the macOS installer package for the command-line client.
#
#   scripts/package-macos-pkg.sh [--no-build]
#
# It installs what scripts/stage-cli.sh lays out under /usr/local.
#
# Output: target/dist/hydra-cli-<version>-macos-<amd64|arm64>.pkg

set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Darwin ] || { echo "error: the pkg must be built on macOS" >&2; exit 1; }

BUILD=1
case "${1:-}" in
  "") ;;
  --no-build) BUILD=0 ;;
  *) echo "usage: $0 [--no-build]" >&2; exit 2 ;;
esac
[ "$BUILD" = 0 ] || cargo build --release --locked -p hya-cli

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BIN="target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release/hydra"
# The package is named after the target, not after the build host.
case "${CARGO_BUILD_TARGET:-$(uname -m)}" in
  x86_64*)        ARCH=amd64 ;;
  aarch64*|arm64) ARCH=arm64 ;;
  *) echo "error: unsupported architecture" >&2; exit 1 ;;
esac

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
scripts/stage-cli.sh "$BIN" "$TMP/root/usr/local"

mkdir -p target/dist
PKG="target/dist/hydra-cli-${VERSION}-macos-${ARCH}.pkg"
rm -f "$PKG"
pkgbuild --root "$TMP/root" \
  --identifier io.github.sensifai-bv.hydra-cli \
  --version "${VERSION%%-*}" \
  --install-location / \
  "$PKG" >/dev/null
echo "built: $PKG"
echo "(unsigned: right-click > Open, or: sudo installer -pkg \"$PKG\" -target /)"
