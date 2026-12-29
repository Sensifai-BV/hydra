#!/usr/bin/env bash
# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Write Formula/hydra-cli.rb for a release.
#
#   scripts/update-homebrew.sh [vX.Y.Z] [TAP_DIR]
#
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

VERSION="${1:-}"
if [ -z "$VERSION" ]; then
  VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
fi
VERSION="${VERSION#v}"
TAG="v${VERSION}"
TAP_DIR="${2:-${HOMEBREW_TAP_DIR:-../homebrew-tap}}"

echo "Updating Homebrew tap at ${TAP_DIR} for version ${VERSION} (tag ${TAG})..."

mkdir -p "${TAP_DIR}/Formula"

SOURCE_URL="https://github.com/Sensifai-BV/hydra/archive/refs/tags/${TAG}.tar.gz"
echo "Fetching source tarball SHA256..."
FORMULA_SHA=$(curl -fsSL "$SOURCE_URL" | sha256sum | awk '{print $1}') || FORMULA_SHA=""
if [ -z "$FORMULA_SHA" ]; then
  echo "warning: could not fetch remote tarball; computing from git archive" >&2
  TMP_TAR=$(mktemp)
  git archive --format=tar.gz --prefix="hydra-${VERSION}/" "$TAG" -o "$TMP_TAR"
  FORMULA_SHA=$(sha256sum "$TMP_TAR" | awk '{print $1}')
  rm -f "$TMP_TAR"
fi

# Update ${TAP_DIR}/Formula/hydra-cli.rb
cat > "${TAP_DIR}/Formula/hydra-cli.rb" <<EOF
class HydraCli < Formula
  desc "Transfer files with curl's options, large ones over many connections"
  homepage "https://github.com/Sensifai-BV/hydra"
  url "https://github.com/Sensifai-BV/hydra/archive/refs/tags/${TAG}.tar.gz"
  sha256 "${FORMULA_SHA}"
  license "GPL-3.0-or-later"
  head "https://github.com/Sensifai-BV/hydra.git", branch: "main"

  depends_on "rust" => :build

  conflicts_with "hydra", because: "both install \`hydra\` binaries"

  def install
    system "cargo", "install", *std_cargo_args(path: "crates/hydra-cli")

    man1.install Dir["docs/man/*.1"] if Dir.exist?("docs/man")

    generate_completions_from_executable(bin/"hydra", "completions")

    # "hydra" is also THC-Hydra, which Homebrew ships as hydra too, and three
    # letters types better for a command run as often as a download. A
    # symlink, so it follows whatever "hydra" this keg has.
    bin.install_symlink bin/"hydra" => "hya"
    # A completion script names the command it completes, so the short name
    # needs its own set.
    generate_completions_from_executable(bin/"hydra", "completions", "--bin-name", "hya",
                                         base_name: "hya")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/hydra --version")
    assert_match version.to_s, shell_output("#{bin}/hya --version")
  end
end
EOF

echo "Tap at ${TAP_DIR} updated successfully."
