#!/usr/bin/env bash
# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Remove the hydra command from Linux or macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/uninstall.sh | bash
#   ... | bash -s -- --prefix DIR   # only this prefix
#
# Removes exactly what install.sh created: hydra, the hya shorthand and the man
# pages, from /usr/local and ~/.local. Downloads are never touched.

set -euo pipefail

PREFIX=""
REMOVED=0

# Under `curl ... | sudo bash`, ~/.local means the caller's, not root's.
if [ -n "${SUDO_USER:-}" ] && [ "${SUDO_USER}" != root ] && [ "$(id -u)" = 0 ]; then
  USER_HOME=$(eval echo "~$SUDO_USER")
else
  USER_HOME="$HOME"
fi

while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) PREFIX="$2"; shift ;;
    *) echo "usage: uninstall.sh [--prefix DIR]" >&2; exit 2 ;;
  esac
  shift
done

case "$(uname -s)" in
  Linux|Darwin) ;;
  *) echo "error: unsupported OS $(uname -s) (use uninstall.ps1 on Windows)" >&2; exit 1 ;;
esac

# rm_path PATH — remove a file, with sudo when it is not ours to delete.
rm_path() {
  local p="$1" SUDO=""
  [ -e "$p" ] || [ -L "$p" ] || return 0
  if [ ! -w "$(dirname "$p")" ] && command -v sudo >/dev/null 2>&1; then SUDO="sudo"; fi
  $SUDO rm -f "$p"
  echo "removed $p"
  REMOVED=1
}

# Packages belong to their package manager; don't reach into /usr.
if command -v dpkg >/dev/null 2>&1 && dpkg -s hydra-cli >/dev/null 2>&1; then
  echo "note: hydra was installed as a package; also run: sudo apt remove hydra-cli" >&2
elif command -v rpm >/dev/null 2>&1 && rpm -q hydra-cli >/dev/null 2>&1; then
  echo "note: hydra was installed as a package; also run: sudo dnf remove hydra-cli" >&2
elif command -v brew >/dev/null 2>&1 && brew list --formula hydra-cli >/dev/null 2>&1; then
  echo "note: hydra was installed with Homebrew; to remove it run: brew uninstall hydra-cli" >&2
fi

# Man pages, by exact name: a glob like hydra*.1 could hit the unrelated
# THC hydra(1) if it shares the prefix.
MAN_PAGES=(hydra.1 hya.1 hydra-interactive.1 hydra-checksum.1 hydra-parity.1
           hydra-formats.1 hydra-bench.1 hydra-completions.1 hydra-host.1)

# rm_alias PATH TARGET — remove the hya shorthand, but only while it is still
# the symlink install.sh made. Someone else's `hya` on the same prefix keeps
# the name; that is the whole point of installing it non-destructively.
rm_alias() {
  [ -L "$1" ] || return 0
  case "$(readlink "$1")" in
    hydra|"$2") rm_path "$1" ;;
    *) ;;
  esac
}

if [ -n "$PREFIX" ]; then PREFIXES=("$PREFIX"); else PREFIXES=(/usr/local "$USER_HOME/.local"); fi
for prefix in "${PREFIXES[@]}"; do
  rm_alias "$prefix/bin/hya" "$prefix/bin/hydra"
  rm_path "$prefix/bin/hydra"
  for m in "${MAN_PAGES[@]}"; do
    rm_path "$prefix/share/man/man1/$m"
    rm_path "$prefix/share/man/man1/$m.gz"
  done
done

if [ "$REMOVED" = 1 ]; then
  echo "done."
else
  echo "nothing to remove; hydra does not appear to be installed."
fi
