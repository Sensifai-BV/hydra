# Hydra — build and packaging entry points.
#
#   make build      release build of the hydra command
#   make deb        Debian/Ubuntu package                 -> target/dist/*.deb
#   make rpm        Fedora/RHEL/openSUSE package          -> target/dist/*.rpm
#   make linux      both deb and rpm
#   make pkg        macOS installer package               -> target/dist/*.pkg
#   make package    the right artifact(s) for the OS make runs on
#
#   make ffi        the embeddable C library (static + shared) -> target/<profile>
#   make header     regenerate include/hydra.h from the Rust definitions
#   make header-check  fail if include/hydra.h is out of date
#   make ffi-compat the ABI 1 stability gate (docs/ffi/ABI.md)
#   make ffi-test   the FFI test suite plus the C ABI conformance program
#   make ffi-dist   a release archive of libhydra for the host target
#   make ffi-android  libhydra for the four Android ABIs (needs the NDK)
#   make ffi-apple  Hydra.xcframework: iOS device, simulator and macOS
#
# PROFILE=dist make build   selects the smaller panic=abort profile (Cargo.toml).

UNAME   := $(shell uname -s)
PROFILE ?= release
CARGO   ?= cargo

.PHONY: all build cli deb rpm linux pkg package clean fmt lint test audit \
        require-macos require-linux ffi header header-check ffi-compat \
        ffi-test ffi-dist ffi-android ffi-apple

all: build

build cli:
	$(CARGO) build --profile $(PROFILE) -p hya-cli

# The embeddable library. Builds every crate-type the manifest declares, so one
# invocation produces libhydra.a AND the shared library; the same include/hydra.h
# works against either.
#
# NOT built by `make build`: libhydra is a separate deliverable for third
# parties, and most builds are not changing it.
ffi:
	$(CARGO) build --profile $(PROFILE) -p hya-ffi
	@echo
	@echo "libhydra artifacts in target/$(PROFILE):"
	@ls -1 target/$(PROFILE)/libhydra.a target/$(PROFILE)/libhydra.so \
	      target/$(PROFILE)/libhydra.dylib target/$(PROFILE)/hydra.dll \
	      target/$(PROFILE)/hydra.lib 2>/dev/null || true
	@echo "header: include/hydra.h"

# include/hydra.h is generated and committed. Generated so it cannot drift from
# the implementation; committed so consuming libhydra needs no Rust toolchain.
header:
	scripts/gen-ffi-header.sh

header-check:
	scripts/gen-ffi-header.sh --check

# The other half of header-check. That one asks whether the header still matches
# the Rust; this one asks whether the change was ALLOWED -- every enumerator
# value, field offset, struct size and exported symbol in ABI 1 is frozen in
# crates/hydra-ffi/abi/abi-1.manifest, and additions the contract permits pass
# while movements do not. The rules are in docs/ffi/ABI.md.
ffi-compat:
	scripts/ffi-abi-compat.sh

# The Rust ABI suite, then the C conformance program. The second half is the one
# that catches a header that does not compile or a symbol that is not in the
# archive -- things no Rust test can see.
ffi-test:
	$(CARGO) test -p hya-ffi --all-targets
	scripts/ffi-abi-compat.sh
	scripts/ffi-c-example.sh

# Release archives. These call the SAME scripts the release workflow runs --
# an official artifact produced by steps that live only in a YAML file is one
# nobody outside CI can reproduce, and the point of libhydra is that somebody
# else compiles it into their own application.
#
#   make ffi-dist TARGET=aarch64-unknown-linux-musl   cross-compile
ffi-dist:
ifdef TARGET
	scripts/build-ffi.sh --target $(TARGET)
else
	scripts/build-ffi.sh
endif

ffi-android:
	scripts/package-ffi-android.sh

ffi-apple: require-macos
	scripts/package-ffi-apple.sh

deb: require-linux
	scripts/package-linux.sh deb

rpm: require-linux
	scripts/package-linux.sh rpm

linux: require-linux
	scripts/package-linux.sh all

pkg: require-macos
	scripts/package-macos-pkg.sh

package:
ifeq ($(UNAME),Darwin)
	$(MAKE) pkg
else
	$(MAKE) linux
endif

require-macos:
	@[ "$(UNAME)" = Darwin ] || { echo "error: this target must run on macOS (found $(UNAME))" >&2; exit 1; }

require-linux:
	@[ "$(UNAME)" = Linux ] || { echo "error: this target must run on Linux (found $(UNAME))" >&2; exit 1; }

clean:
	$(CARGO) clean
	rm -rf target/dist

fmt:
	cargo fmt --all

lint:
	cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
	cargo test --workspace --all-features

audit:
	cargo audit --deny warnings
