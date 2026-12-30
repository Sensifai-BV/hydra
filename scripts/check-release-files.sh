#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Fail unless DIR holds every file a release must carry.
#
#   scripts/check-release-files.sh DIR VERSION PRERELEASE
#
# A target added to or removed from .github/workflows/release.yml needs the
# same change here.
set -euo pipefail

if [ $# -ne 3 ]; then
    echo "usage: $0 DIR VERSION true|false" >&2
    exit 2
fi
dir=$1 version=$2 prerelease=$3
ffi=$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../crates/hydra-ffi/Cargo.toml" | head -1)

expected=(
    "hydra-cli-$version-"{linux,macos}-{amd64,arm64}.tar.gz
    "hydra-cli-$version-macos-"{amd64,arm64}.pkg
    "hydra-cli-$version-windows-"{amd64,arm64}.zip
    "libhydra-$ffi-"{x86_64,aarch64}-unknown-linux-{gnu,musl}.tar.gz
    "libhydra-$ffi-armv7-unknown-linux-gnueabihf.tar.gz"
    "libhydra-$ffi-"{x86_64,aarch64}-apple-darwin.tar.gz
    "libhydra-$ffi-"{x86_64,aarch64}-pc-windows-msvc.zip
    "libhydra-$ffi-"{android,apple}.zip
)
if [ "$prerelease" != true ]; then
    expected+=(
        "hydra-cli_${version}_"{amd64,arm64}.deb
        "hydra-cli-$version-1."{x86_64,aarch64}.rpm
    )
fi

missing=0
for file in "${expected[@]}"; do
    if [ ! -s "$dir/$file" ]; then
        echo "::error::missing from the release: $file"
        missing=$((missing + 1))
    fi
done
if [ "$missing" -gt 0 ]; then
    echo "$missing of ${#expected[@]} files are missing; nothing was published." >&2
    echo "Use \"Re-run failed jobs\" on this workflow run to build them and publish." >&2
    exit 1
fi
echo "all ${#expected[@]} release files are present"
