#!/usr/bin/env bash
# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the hydra-cli Linux packages.
#
#   scripts/package-linux.sh deb|rpm|all [--no-build]
#
# Both carry what scripts/stage-cli.sh lays out under /usr. The package is
# named hydra-cli because plain "hydra" is the THC login cracker in distro
# repos, and both ship /usr/bin/hydra, hence the Conflicts tag as well.
#
# With CARGO_BUILD_TARGET set to a musl target, as the release does, the binary
# is static and the packages install on any distribution.

set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO"

CMD="${1:-all}"
[ $# -gt 0 ] && shift
BUILD=1
while [ $# -gt 0 ]; do
  case "$1" in
    --no-build) BUILD=0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
case "$CMD" in
  deb|rpm|all) ;;
  *) echo "usage: $0 deb|rpm|all [--no-build]" >&2; exit 2 ;;
esac
[ "$(uname -s)" = Linux ] || { echo "error: Linux packages must be built on Linux" >&2; exit 1; }

NAME=hydra-cli
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# A pre-release version (0.3.0-rc1) has to be spelled differently per format:
# dpkg treats `-` as the start of the Debian revision and would sort
# 0.3.0-rc1 *after* the final 0.3.0, so the suffix becomes `~rc1`, which sorts
# before it. rpm forbids `-` in Version entirely, so the suffix moves into
# Release as 0.<suffix> (which sorts before the plain release's `1`).
DEB_VERSION="${VERSION/-/~}"
RPM_VERSION="${VERSION%%-*}"
RPM_RELEASE=1
if [ "$VERSION" != "$RPM_VERSION" ]; then
  RPM_RELEASE="0.${VERSION#*-}"
  RPM_RELEASE="${RPM_RELEASE//-/.}"
fi
SUMMARY="Transfer files with curl's options, large ones over many connections"
OUT="$REPO/target/dist"
mkdir -p "$OUT"

if [ "$BUILD" = 1 ]; then
  cargo build --release --locked -p hya-cli
fi
BIN="target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release/hydra"
[ -x "$BIN" ] || { echo "missing $BIN (build failed?)" >&2; exit 1; }
case "${CARGO_BUILD_TARGET:-}" in
  *-musl) DEPENDS="" ;;
  *)      DEPENDS="libc6, libgcc-s1" ;;
esac

stage() { # <root>
  scripts/stage-cli.sh "$BIN" "$1/usr"
  mkdir -p "$1/usr/share/doc"
  mv "$1/usr/share/licenses/$NAME" "$1/usr/share/doc/$NAME"
  rmdir "$1/usr/share/licenses"
  # Distro policy; -n keeps the build reproducible.
  gzip -9n "$1"/usr/share/man/man1/*.1
}

build_deb() {
  command -v dpkg-deb >/dev/null 2>&1 || { echo "error: dpkg-deb not found" >&2; exit 1; }
  local DEB_ARCH ROOT
  DEB_ARCH=$(dpkg --print-architecture)
  ROOT=$(mktemp -d)/pkg
  mkdir -p "$ROOT/DEBIAN"
  stage "$ROOT"
  {
    cat <<EOF
Package: $NAME
Version: $DEB_VERSION
Section: net
Priority: optional
Architecture: $DEB_ARCH
Maintainer: Javad Rajabzadeh <ja7ad@live.com>
Homepage: https://github.com/Sensifai-BV/hydra
Conflicts: hydra, hydra-download-manager
EOF
    [ -z "$DEPENDS" ] || echo "Depends: $DEPENDS"
    cat <<EOF
Installed-Size: $(du -ks "$ROOT" | cut -f1)
Description: $SUMMARY
 hydra takes curl's command line and sends curl's requests. A large file is
 fetched over several connections, and from several mirrors at once when more
 than one URL is given; work left on a slow connection moves to a fast one.
 .
 The command is also installed as "hya", because "hydra" is the name of the
 THC-Hydra login tool as well. This package has nothing to do with that one.
EOF
  } > "$ROOT/DEBIAN/control"

  local DEB="$OUT/${NAME}_${DEB_VERSION}_${DEB_ARCH}.deb"
  dpkg-deb --build --root-owner-group "$ROOT" "$DEB" >/dev/null
  echo "built: $DEB"
}

build_rpm() {
  command -v rpmbuild >/dev/null 2>&1 || { echo "error: rpmbuild not found" >&2; exit 1; }
  local RPM_ARCH TOP STAGE
  RPM_ARCH=$(uname -m)
  TOP=$(mktemp -d)
  STAGE="$TOP/stage"
  mkdir -p "$STAGE"
  stage "$STAGE"

  cat > "$TOP/$NAME.spec" <<EOF
Name: $NAME
Version: $RPM_VERSION
Release: $RPM_RELEASE
Summary: $SUMMARY
License: GPL-3.0-or-later
URL: https://github.com/Sensifai-BV/hydra
Conflicts: hydra
Conflicts: hydra-download-manager

%description
hydra takes curl's command line and sends curl's requests. A large file is
fetched over several connections, and from several mirrors at once when more
than one URL is given; work left on a slow connection moves to a fast one.

The command is also installed as "hya", because "hydra" is the name of the
THC-Hydra login tool as well. This package has nothing to do with that one.

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}
cp -a $STAGE/. %{buildroot}/

%files
/usr/bin/hydra
/usr/bin/hya
/usr/share/doc/$NAME/
/usr/share/man/man1/hydra*.1.gz
/usr/share/man/man1/hya.1.gz
/usr/share/bash-completion/completions/*
/usr/share/zsh/site-functions/*
/usr/share/fish/vendor_completions.d/*
EOF

  rpmbuild -bb \
    --define "_topdir $TOP" \
    --define "debug_package %{nil}" \
    --define "_build_id_links none" \
    --buildroot "$TOP/buildroot" \
    --target "$RPM_ARCH" \
    "$TOP/$NAME.spec" >/dev/null
  cp "$TOP"/RPMS/*/*.rpm "$OUT/"
  echo "built: $OUT/$(basename "$TOP"/RPMS/*/*.rpm)"
}

case "$CMD" in
  deb) build_deb ;;
  rpm) build_rpm ;;
  all) build_deb; build_rpm ;;
esac
