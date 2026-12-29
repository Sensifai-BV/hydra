#!/usr/bin/env bash
# Copyright (C) 2026 Javad Rajabzadeh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Install the hydra command on Linux or macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
#   wget -qO- https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
#   ... | bash -s -- --version vX.Y.Z   # pin a release instead of the latest
#   ... | bash -s -- --beta             # newest -rc pre-release when ahead of it
#   ... | bash -s -- --prefix ~/.local  # default /usr/local, else ~/.local
#
# Installs <prefix>/bin/hydra, the short name <prefix>/bin/hya, and the man
# pages. uninstall.sh removes the same files.

set -euo pipefail

REPO="Sensifai-BV/hydra"
VERSION=""
PREFIX=""
BETA=0

usage() {
  cat >&2 <<EOF
Usage: install.sh [--version vX.Y.Z] [--beta] [--prefix DIR]

  --version TAG    install a specific release tag (default: latest)
  --beta           install the newest -rc pre-release when it is ahead of the
                   latest stable release (otherwise the stable release)
  --prefix DIR     install root (default: /usr/local, falling back to ~/.local)
EOF
  exit 2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="$2"; shift ;;
    --beta) BETA=1 ;;
    --prefix) PREFIX="$2"; shift ;;
    -h|--help) usage ;;
    *) echo "unknown option: $1" >&2; usage ;;
  esac
  shift
done

case "$(uname -s)" in
  Linux)  OS="linux" ;;
  Darwin) OS="macos" ;;
  *) echo "error: unsupported OS $(uname -s) (use install.ps1 on Windows)" >&2; exit 1 ;;
esac

case "$(uname -m)" in
  x86_64|amd64)  ARCH="amd64" ;;
  aarch64|arm64) ARCH="arm64" ;;
  *) echo "error: unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

fetch() { # fetch URL [OUTFILE] — curl with a wget fallback
  if command -v curl >/dev/null 2>&1; then
    if [ $# -eq 2 ]; then curl -fSL --proto '=https' -o "$2" "$1"; else curl -fsSL --proto '=https' "$1"; fi
  elif command -v wget >/dev/null 2>&1; then
    if [ $# -eq 2 ]; then wget -qO "$2" "$1"; else wget -qO- "$1"; fi
  else
    echo "error: need curl or wget" >&2; exit 1
  fi
}

ver_gt() { # ver_gt A B — true when A's numeric core is ahead of B's
  awk -v a="${1#v}" -v b="${2#v}" 'BEGIN{
    sub(/[-+].*/, "", a); sub(/[-+].*/, "", b)
    n = split(a, x, "."); m = split(b, y, ".")
    for (i = 1; i <= 3; i++) {
      ai = (i <= n ? x[i] : 0) + 0; bi = (i <= m ? y[i] : 0) + 0
      if (ai > bi) exit 0
      if (ai < bi) exit 1
    }
    exit 1
  }'
}

link_cli_alias() { # <prefix>/bin/hya -> hydra
  # `hydra` is also THC-Hydra, the login auditor Debian, Ubuntu, Kali, Arch
  # and Homebrew all ship, so a machine can easily carry two of them on PATH
  # — and three letters is a friendlier thing to type for a command run as
  # often as a download. Hence the short name, as a RELATIVE symlink that
  # keeps working if the prefix is ever moved.
  local alias_path="$BIN_DIR/hya"
  if [ -L "$alias_path" ]; then
    # Only a link that is already ours may be rewritten.
    case "$(readlink "$alias_path")" in
      hydra|"$BIN_DIR/hydra") ;;
      *) echo "note: $alias_path points somewhere else; left alone" >&2; return 0 ;;
    esac
  elif [ -e "$alias_path" ]; then
    echo "note: $alias_path already exists; left alone (use hydra instead)" >&2
    return 0
  fi
  $SUDO ln -sfn hydra "$alias_path"
  echo "linked $alias_path -> hydra"
}

if [ -z "$VERSION" ]; then
  # Capture the JSON before parsing: grep -m1 on a live curl pipe closes it
  # early, which makes curl fail with exit 56 under pipefail.
  RELEASE_JSON=$(fetch "https://api.github.com/repos/${REPO}/releases/latest") || RELEASE_JSON=""
  VERSION=$(printf '%s\n' "$RELEASE_JSON" | grep -m1 '"tag_name"' | cut -d'"' -f4 || true)
  [ -n "$VERSION" ] || { echo "error: could not resolve the latest release tag" >&2; exit 1; }
  if [ "$BETA" = 1 ]; then
    # The newest -rc pre-release wins only while its version is ahead of the
    # stable release; once stable catches up, --beta installs stable.
    LIST_JSON=$(fetch "https://api.github.com/repos/${REPO}/releases?per_page=30") || LIST_JSON=""
    RC_TAG=$(printf '%s\n' "$LIST_JSON" | grep -o '"tag_name": *"[^"]*"' | cut -d'"' -f4 | grep -m1 -- '-rc' || true)
    if [ -n "$RC_TAG" ] && ver_gt "$RC_TAG" "$VERSION"; then
      VERSION="$RC_TAG"
    fi
  fi
fi
VER="${VERSION#v}"
# Assets are named from the workspace manifest version, which may stay on the
# plain release version while the tag carries a pre-release suffix: the
# v0.3.2-rc release ships hydra-0.3.2-* files. Try the tag spelling first, then
# the tag without its suffix.
CORE="${VER%%-*}"
if [ "$CORE" != "$VER" ]; then
  CANDIDATES="$VER $CORE"
else
  CANDIDATES="$VER"
fi
DL_BASE="https://github.com/${REPO}/releases/download/${VERSION}"

# Prefix: /usr/local when writable (or sudo is available), else ~/.local.
SUDO=""
if [ -z "$PREFIX" ]; then
  if [ -w /usr/local/bin ] 2>/dev/null || [ -w /usr/local ]; then
    PREFIX="/usr/local"
  elif command -v sudo >/dev/null 2>&1; then
    PREFIX="/usr/local"; SUDO="sudo"
  else
    PREFIX="$HOME/.local"
  fi
elif [ ! -w "$PREFIX" ] && [ -e "$PREFIX" ] && command -v sudo >/dev/null 2>&1; then
  SUDO="sudo"
fi
BIN_DIR="$PREFIX/bin"

echo "hydra ${VERSION} -> ${PREFIX}  [${OS}/${ARCH}]"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

NAME=""
for CAND in $CANDIDATES; do
  TRY="hydra-cli-${CAND}-${OS}-${ARCH}"
  echo "downloading ${DL_BASE}/${TRY}.tar.gz"
  # Missing the first spelling is expected on a pre-release tag, so only the
  # last candidate's failure is worth reporting.
  if [ "$CAND" = "$CORE" ]; then
    if fetch "${DL_BASE}/${TRY}.tar.gz" "$TMP/${TRY}.tar.gz"; then NAME="$TRY"; break; fi
  elif fetch "${DL_BASE}/${TRY}.tar.gz" "$TMP/${TRY}.tar.gz" 2>/dev/null; then
    NAME="$TRY"; break
  fi
  rm -f "$TMP/${TRY}.tar.gz"
done
[ -n "$NAME" ] || { echo "error: no archive for ${OS}/${ARCH} in release ${VERSION}" >&2; exit 1; }
tar -xzf "$TMP/${NAME}.tar.gz" -C "$TMP"
SRC="$TMP/$NAME"

$SUDO mkdir -p "$BIN_DIR"
# An earlier install may have left a symlink here; replace it, not its target.
$SUDO rm -f "$BIN_DIR/hydra"
$SUDO install -m 755 "$SRC/hydra" "$BIN_DIR/hydra"
echo "installed $BIN_DIR/hydra"
link_cli_alias

if [ -d "$SRC/man" ]; then
  MAN_DIR="$PREFIX/share/man/man1"
  $SUDO mkdir -p "$MAN_DIR"
  for m in "$SRC"/man/*.1; do
    $SUDO install -m 644 "$m" "$MAN_DIR/$(basename "$m")"
  done
  echo "installed man pages into $MAN_DIR (try: man hydra)"
fi

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "note: $BIN_DIR is not on your PATH" >&2 ;;
esac

echo "done."
