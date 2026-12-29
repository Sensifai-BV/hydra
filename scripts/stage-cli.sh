#!/usr/bin/env bash
# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Lay out one built `hydra` binary the way every package installs it.
#
#   scripts/stage-cli.sh BINARY PREFIX
#
#   PREFIX/bin/hydra, and hya -> hydra
#   PREFIX/share/man/man1/*.1
#   PREFIX/share/licenses/hydra-cli/
#   shell completions for both names
#
# Completions come from the binary itself. A cross-built one cannot run here,
# so set HYDRA_HOST_BIN to a native build of the same source; without either
# they are left out.
set -euo pipefail

[ $# -eq 2 ] || { echo "usage: $0 BINARY PREFIX" >&2; exit 2; }
BIN=$1
PREFIX=$2
cd "$(dirname "$0")/.."

mkdir -p "$PREFIX/bin" "$PREFIX/share/man/man1" "$PREFIX/share/licenses/hydra-cli"
install -m 755 "$BIN" "$PREFIX/bin/hydra"
# Relative, so it resolves inside whatever root the package is unpacked into.
ln -sf hydra "$PREFIX/bin/hya"
install -m 644 docs/man/*.1 "$PREFIX/share/man/man1/"
install -m 644 LICENSE LICENSING.md THIRD-PARTY-NOTICES.md "$PREFIX/share/licenses/hydra-cli/"

GEN=${HYDRA_HOST_BIN:-$BIN}
if ! "$GEN" --version >/dev/null 2>&1; then
  echo "note: $GEN does not run on this machine; no shell completions" >&2
  exit 0
fi
BASH_DIR="$PREFIX/share/bash-completion/completions"
ZSH_DIR="$PREFIX/share/zsh/site-functions"
FISH_DIR="$PREFIX/share/fish/vendor_completions.d"
mkdir -p "$BASH_DIR" "$ZSH_DIR" "$FISH_DIR"
for name in hydra hya; do
  "$GEN" completions bash --bin-name "$name" > "$BASH_DIR/$name"
  "$GEN" completions zsh --bin-name "$name" > "$ZSH_DIR/_$name"
  "$GEN" completions fish --bin-name "$name" > "$FISH_DIR/$name.fish"
done
