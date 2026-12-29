---
title: Install
description: Install Hydra on macOS, Linux and Windows with a script, Homebrew, a Linux package or from source.
---
# Install

The command is called `hydra`. It is also installed as `hya`, a short name for machines that already have another program called `hydra`.

## Install script

On macOS and Linux use curl or wget, and on Windows use PowerShell:

<div class="tabs">
<div title="curl">

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
```

</div>
<div title="wget">

```bash
wget -qO- https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
```

</div>
<div title="PowerShell">

```powershell
irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.ps1 | iex
```

</div>
</div>

The script finds your system and processor (x86-64 or ARM64) and installs the latest release. On macOS and Linux it goes to `/usr/local`, or to `~/.local` when that is not writable. On Windows it goes to `%LOCALAPPDATA%\Programs\Hydra`.

To choose another folder, or a certain release:

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash -s -- --prefix ~/tools
```

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash -s -- --version vX.Y.Z
```

Add `--beta` (`-Beta` in PowerShell) to get a release candidate when there is one newer than the last stable release.

## Homebrew

```bash
brew install ja7ad/tap/hydra-cli
```

## Ubuntu

```bash
sudo add-apt-repository ppa:sonycore/hydra
```

```bash
sudo apt update && sudo apt install hydra-cli
```

The package is `hydra-cli`. The package called `hydra` in the Ubuntu archive is THC-Hydra, a login auditor, which is unrelated. On Debian, use the `.deb` from the [releases page](https://github.com/Sensifai-BV/hydra/releases).

## Fedora

```bash
sudo dnf copr enable sonycore/hydra
```

```bash
sudo dnf install hydra-cli
```

## Arch Linux

```bash
paru -S hydra-cli
```

`hydra-cli-bin` is the same program already compiled.

## Download a file

Every [release](https://github.com/Sensifai-BV/hydra/releases) has archives for each system, `.deb` and `.rpm` packages, and a `.pkg` for macOS. `SHA256SUMS.txt` lists their digests. The Linux build is static, so one file runs on any distribution, Alpine and old LTS releases included.

## From source

You need a current [Rust](https://rustup.rs) toolchain.

```bash
git clone https://github.com/Sensifai-BV/hydra.git
```

```bash
cd hydra && cargo build --release
```

The program is `target/release/hydra`.

## Shell completion

```bash
hydra install-completions
```

This writes completions for the shell you are using. `hydra completions bash` prints them instead; `zsh`, `fish`, `powershell` and `elvish` work too.

## Uninstall

On macOS and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/uninstall.sh | bash
```

On Windows:

```powershell
irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/uninstall.ps1 | iex
```

A package is removed with the tool that installed it, such as `brew uninstall hydra-cli`. Your downloads are never touched.
