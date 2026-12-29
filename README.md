<p align="center">
  <img src="docs/logo.png" alt="HYDRA Logo" width="180">
</p>

<h1 align="center">Hydra</h1>

<p align="center">
  <strong>No range is final. No connection waits.</strong><br>
  A fast, resilient, multi-source file retriever and download engine for Windows, macOS, and Linux.
</p>

<p align="center">
  <a href="https://crates.io/crates/hya-core"><img src="https://img.shields.io/crates/v/hya-core.svg?style=flat-square" alt="crates.io"></a>
  <a href="https://docs.rs/hya-core"><img src="https://img.shields.io/docsrs/hya-core?style=flat-square" alt="docs.rs"></a>
  <a href="https://codecov.io/gh/Sensifai-BV/hydra"><img src="https://codecov.io/gh/Sensifai-BV/hydra/graph/badge.svg?token=bQuMUwagma" alt="Coverage"/></a>
  <a href="https://github.com/Sensifai-BV/hydra/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Sensifai-BV/hydra/ci.yml?branch=main&label=CI&style=flat-square" alt="CI Status"></a>
  <a href="LICENSING.md"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later%20%7C%20MIT%2FApache--2.0-blue?style=flat-square" alt="License"></a>
  <img src="https://img.shields.io/badge/rust-2021%20edition-orange?style=flat-square" alt="Rust Edition">
</p>

---

## Contents

- [Overview](#overview)
- [Key Features](#key-features)
  - [Engine](#engine)
  - [CLI](#cli)
- [Installation](#installation)
  - [Quick Install (Bash / PowerShell)](#quick-install-bash--powershell)
  - [Homebrew (macOS / Linux)](#homebrew-macos--linux)
  - [Linux Packages (Ubuntu PPA / Fedora COPR / Arch Linux AUR)](#linux-packages-ubuntu-ppa--fedora-copr--arch-linux-aur)
  - [From Source](#from-source)
- [Embedding HYDRA — `libhydra`](#embedding-hydra--libhydra)
  - [Platform guides](#platform-guides)
- [Uninstall](#uninstall)
  - [Quick Uninstall (prebuilt installs)](#quick-uninstall-prebuilt-installs)
- [Contributing](#contributing)
- [Code signing policy](#code-signing-policy)
- [License](#license)

---

## Overview

**Hydra** is an open-source command-line client and an embeddable engine for network transfers: a high-performance alternative to `aria2`, `axel`, `wget` and `curl`. A large download is fetched over several connections, and from several mirrors at once when you name them. The command also understands `curl`'s options and exit codes, so existing scripts keep working.

Two findings about multi-source downloads shape how it does that:

- **No range is final.** An HTTP client can end a range early by closing its side, without a message to the server. Work on a slow connection can therefore be handed to a fast one at any moment, and the cost is paid per repair instead of per chunk.
- **No connection waits.** A request costs its connection a setup time only while nothing else arrives on it. Hydra asks for the bytes it takes over before the faster connection runs dry, so the setup is hidden behind data that is still arriving.

## Key Features

<table>
<tr><td valign="top" width="33%">

### Engine

- **Adaptive Concurrency** — splits files across connections and mirrors, rebalancing live
- **Range Stealing** — reassigns work from slow peers to fast ones, requested before the fast one runs dry
- **Stall Detection** — statistical estimators catch degraded connections early
- **Broad Protocol Support** — HTTP(S), FTP, CONNECT tunneling, SOCKS4/4a/5
- **Integrity Checks** — checksum manifests plus Reed–Solomon bitrot protection
- **Flat Memory Use** — direct positioned writes keep RAM usage constant

</td><td valign="top" width="33%">

### CLI

- **`hydra` or `hya`** — the same CLI under a short second name, on every platform
- **`curl`'s Command Line** — the same options, letters, output and exit codes, `~/.curlrc` included
- **`wget` Mode** — `hydra --compat wget …`, or a link named `wget`
- **Interactive TUI** — manage, pause, resume, and monitor queued downloads
- **Smart File Sorting** — content-based type detection and auto-sort
- **Remote Checksum Lookup** — verify server-advertised digests before or after download

</td></tr>
</table>

---

## Installation

### Quick Install (Bash / PowerShell)

**macOS / Linux**:

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
```

or with `wget`:

```bash
wget -qO- https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash
```

**Windows (PowerShell)**:

```powershell
irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.ps1 | iex
```

The scripts detect your OS and architecture (amd64/arm64), fetch the matching archive from the [latest GitHub release](https://github.com/Sensifai-BV/hydra/releases/latest), and install it — on Linux and macOS to `/usr/local` (falling back to `~/.local`; override with `--prefix DIR`), on Windows to `%LOCALAPPDATA%\Programs\Hydra`. The CLI lands under both `hydra` and the short `hya`; an existing `hya` on the same prefix is never overwritten. Pin a release with `--version vX.Y.Z` / `-Version vX.Y.Z`, or download the archives yourself from the [releases page](https://github.com/Sensifai-BV/hydra/releases).

**Linux compatibility.** The release archive, the `.deb` and the `.rpm` carry a
static musl build with no shared library of any kind, so they work on any
distribution — old LTS releases, minimal containers, Alpine — regardless of its
glibc.

**Beta channel** — `--beta` (`-Beta` on Windows) installs the newest `-rc` pre-release when it is ahead of the latest stable release; otherwise it installs the stable release:

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.sh | bash -s -- --beta
```

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/install.ps1))) -Beta
```

### Homebrew (macOS / Linux)

```bash
brew install ja7ad/tap/hydra-cli
```

### Linux Packages (Ubuntu PPA / Fedora COPR / Arch Linux AUR)

**Ubuntu / Debian-based (Launchpad PPA)**:

```bash
sudo add-apt-repository ppa:sonycore/hydra
sudo apt update
sudo apt install hydra-cli
```

> The package is `hydra-cli`, not `hydra` — `hydra` in the
> Ubuntu archive is THC-Hydra, the login cracker, and it is what
> `apt install hydra` gives you.

> PPA Repository: [launchpad.net/~sonycore/+archive/ubuntu/hydra](https://launchpad.net/~sonycore/+archive/ubuntu/hydra)

**Fedora / RHEL-based (Fedora COPR)**:

```bash
sudo dnf copr enable sonycore/hydra
sudo dnf install hydra-cli
```

> COPR Repository: [copr.fedorainfracloud.org/coprs/sonycore/hydra](https://copr.fedorainfracloud.org/coprs/sonycore/hydra/)

**Arch Linux (AUR)**:

Build from source:

```bash
paru -S hydra-cli
# or: yay -S hydra-cli
```

Precompiled binary:

```bash
paru -S hydra-cli-bin
# or: yay -S hydra-cli-bin
```

> AUR Packages: [hydra-cli](https://aur.archlinux.org/packages/hydra-cli) | [hydra-cli-bin](https://aur.archlinux.org/packages/hydra-cli-bin)

### From Source

Ensure you have Rust (1.86+) installed:

```bash
git clone https://github.com/Sensifai-BV/hydra.git
cd hydra
cargo build --release
```

The compiled binary will be located at `target/release/hydra`.

---

## Uninstall

### Quick Uninstall (prebuilt installs)

**macOS / Linux**:

```bash
curl -fsSL https://raw.githubusercontent.com/Sensifai-BV/hydra/main/uninstall.sh | bash
```

**Windows (PowerShell)**:

```powershell
irm https://raw.githubusercontent.com/Sensifai-BV/hydra/main/uninstall.ps1 | iex
```

**Homebrew**:

```bash
brew uninstall hydra-cli
```

The scripts remove `hydra`, `hya` and the man pages, and on Windows the `PATH` entry. Downloads are never touched.

---

## Usage

If you know `curl`, you know `hydra`:

```bash
hydra -LO https://example.com/archive.tar.gz                  # save under its own name
hydra -sSf https://example.com/api -H 'Accept: application/json'
hydra --json '{"a":1}' https://example.com/api
hydra -C - -O https://example.com/archive.tar.gz              # continue
```

A download that is saved to a file, is 1 MiB or larger and comes from a server
that supports ranges is fetched over several connections; nothing has to be
switched on. These options are Hydra's own:

```bash
hydra --connections 8 -O https://example.com/big.iso
hydra --mirrors -o big.iso https://a.example/big.iso https://b.example/big.iso
hydra --checksum sha256:… -O https://example.com/big.iso
hydra --cookies-from-browser firefox -O https://example.com/members/big.iso
```

`hydra --help all` lists every option, and `man hydra` explains them. An option
Hydra cannot honour, such as `--ntlm`, ends the command with a message; it is
never ignored.

`hya` is the same CLI under a shorter name and works everywhere `hydra` does.
Every install channel puts both on your `PATH`; use `hya` on a machine that
already has [THC-Hydra](https://github.com/vanhauser-thc/thc-hydra), the login
auditor, which is also called `hydra`.

---

## Embedding HYDRA — `libhydra`

`hydra` is the application. **`libhydra` is the engine**, and it is a product
in its own right: a stable **C ABI** over `hya-core` and `hya-net`, with its own
version, its own release archives, its own compatibility promise, and a
permissive MIT-or-Apache licence rather than the CLI's GPL. A desktop
application, an Android app, an iOS app, or a program in Go, Swift, Kotlin,
Dart, C# or Python can run the same download engine without taking the CLI
with it.

```bash
make ffi          # libhydra.a, libhydra.so/.dylib, and include/hydra.h
make ffi-compat   # the ABI 1 stability gate
make ffi-test     # the ABI suite, a C conformance program, and every
                  # published header against the current library
```

```c
#include "hydra.h"

hydra_engine_config_t cfg;
HYDRA_ENGINE_CONFIG_INIT(&cfg);
cfg.state_path = "hydra-state.json";     /* jobs survive a process restart */

hydra_engine_t *engine = hydra_engine_create(&cfg);

const char *urls[] = { "https://example.com/big.iso" };
hydra_job_config_t job;
HYDRA_JOB_CONFIG_INIT(&job);
job.urls = urls; job.url_count = 1; job.output_path = "big.iso";

hydra_job_id_t id;
hydra_job_create(engine, &job, &id);
hydra_job_start(engine, id);
```

Job identity is a durable `uint64_t` rather than a pointer, so it survives an
app restart, a UI rebuild or a killed Android service; the event queue is the
asynchronous interface, so it becomes a Go channel, a Kotlin `Flow`, a Swift
`AsyncStream` or a Dart `Stream`; and file bytes never cross the boundary, so
resident memory stays independent of object size.

The ABI is frozen and mechanically enforced. Within ABI 1 no field moves, no
enumerator is renumbered and no symbol disappears; CI checks the whole layout
against a committed manifest and compiles every header this project has ever
published against the library built from the current branch.
[**docs/ffi/ABI.md**](docs/ffi/ABI.md) is the specification — design
principles, the stability policy, and what the guarantees actually cover.

Every release publishes a prebuilt archive — static library, shared library,
header, pkg-config metadata and these guides — for Linux (glibc and musl),
macOS, Windows, Android and iOS. Any other target builds from source with
`scripts/build-ffi.sh --target <triple>`, the same script CI runs.

### Platform guides

| | |
|---|---|
| [**The ABI specification**](docs/ffi/ABI.md) | Design principles, the ABI 1 stability policy, ownership, events, enforcement |
| [Getting started](docs/ffi/README.md) | The contract, the archive layout, sixty seconds of C |
| [Linux](docs/ffi/linux.md) | glibc vs musl, pkg-config, CMake, containers, systemd |
| [macOS](docs/ffi/macos.md) | universal binaries, Xcode, App Sandbox, notarisation |
| [Windows](docs/ffi/windows.md) | MSVC, the static CRT, `hydra.lib` vs `hydra.dll` |
| [Android](docs/ffi/android.md) | jniLibs, JNI, CMake, `Flow`, background execution |
| [iOS](docs/ffi/ios.md) | `Hydra.xcframework`, SwiftPM, `AsyncStream`, app lifecycle |
| [Any other platform](docs/ffi/other-platforms.md) | building for a triple outside the release matrix |
| [Language bindings](docs/ffi/bindings.md) | Go, Python, C#, Dart, C++, Zig, and writing your own |

See also [`docs/ffi/ABI.md`](docs/ffi/ABI.md) for the specification,
[`include/hydra.h`](include/hydra.h) for the published declarations, and
[`examples/ffi-c/download.c`](examples/ffi-c/download.c) for a complete C
client with mirrors, pause and resume.

---

## Contributing

Contributions are welcome! Please read the [Contributing Guide](CONTRIBUTING.md) for the project layout, build instructions, pre-submit checks (`fmt`, `clippy`, tests), commit conventions, and how licensing applies to each crate. In short:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

Bug reports and feature requests go to the [issue tracker](https://github.com/Sensifai-BV/hydra/issues); security vulnerabilities should be reported privately via [GitHub security advisories](https://github.com/Sensifai-BV/hydra/security/advisories/new).

---

## Code signing policy

Release files are not code-signed at present. Every release lists their SHA-256 digests in `SHA256SUMS.txt`, and all of them are built from this repository by its release workflow.

**Team roles**

- **Authors:** [committers and contributors](https://github.com/Sensifai-BV/hydra/graphs/contributors)
- **Reviewers:** [@ja7ad](https://github.com/ja7ad)
- **Approvers:** [@ja7ad](https://github.com/ja7ad)

**Privacy policy**

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Hydra makes no automatic requests of its own.

---

## License

- The `hydra` CLI binary is licensed under the **GNU General Public License v3.0 or later** ([GPL-3.0-or-later](LICENSE)).
- The `hya-core`, `hya-net` and `hya-ffi` libraries are dual-licensed under **MIT** or **Apache-2.0** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)).

For more details, see [LICENSING.md](LICENSING.md) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
