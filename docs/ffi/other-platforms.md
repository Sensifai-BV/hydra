# Building libhydra yourself

Build it when there is no archive for your platform, or when you need other
settings. You need Rust and a C compiler for the target. The target must have
Rust's standard library, because the engine uses threads, sockets and files.

## Build

```bash
git clone https://github.com/Sensifai-BV/hydra
cd hydra
scripts/build-ffi.sh
```

The archive is in `target/ffi-dist/`, with the same files as a release. The release
is made with the same script.

| Option | Effect |
|---|---|
| `--target <triple>` | Build for another system. The default is this one. |
| `--static-only` | No shared library, so no linker for the target is needed. |
| `--profile dist` | A smaller library. See [below](#the-dist-profile). |
| `--out DIR` | Another output folder. |
| `--list` | Show the targets of the release. |

## Build for another system

Some parts are written in C and assembly, so Rust alone is not enough. An error such
as `failed to find tool "aarch64-linux-musl-gcc"` means that the C compiler for the
target is missing. Install it and name it:

```bash
rustup target add aarch64-unknown-linux-musl
export CC_aarch64_unknown_linux_musl=aarch64-linux-musl-gcc
export AR_aarch64_unknown_linux_musl=aarch64-linux-musl-ar
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=aarch64-linux-musl-gcc
scripts/build-ffi.sh --target aarch64-unknown-linux-musl
```

Or use [`cross`](https://github.com/cross-rs/cross), which has the compilers in a
container:

```bash
cross rustc --locked -p hya-ffi --target aarch64-unknown-linux-musl \
      --release --crate-type staticlib
```

## Targets that are not tested

These should work, but the project does not build or test them:

| Target | Notes |
|---|---|
| FreeBSD, NetBSD, OpenBSD, illumos | Build on the system itself. |
| `riscv64gc-unknown-linux-gnu`, `powerpc64le-unknown-linux-gnu`, `s390x-unknown-linux-gnu` | Need a C cross compiler. |
| `x86_64-pc-windows-gnu` | For MinGW. |
| Android with a newer API level | `scripts/package-ffi-android.sh --api 24` |

If one of them works for you, please tell us in an
[issue](https://github.com/Sensifai-BV/hydra/issues).

## Test the build

```bash
scripts/ffi-c-example.sh
cargo test -p hya-ffi
```

The first command builds and runs a C program that checks the struct layouts with
your compiler and calls the main functions.

On a 32-bit system the header does not check sizes and offsets, because its table is
for 64-bit pointers.

## The `dist` profile

`--profile dist` makes the library smaller with `panic = "abort"`. The price: a bug
that would stop only one connection then ends your whole process. This can be fine
for an app with one or two downloads. Do not use it for a service with many.
