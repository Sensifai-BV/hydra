# libhydra on macOS

[Getting started](README.md#build-and-run-it) has the basic commands. This page
has what is special on macOS.

## Which archive

| Archive | Contents |
|---|---|
| `libhydra-<v>-apple.zip` | `Hydra.xcframework` for macOS and iOS, and a `Package.swift` |
| `libhydra-<v>-aarch64-apple-darwin` | Apple silicon, with `include/` and `lib/` |
| `libhydra-<v>-x86_64-apple-darwin` | Intel, with `include/` and `lib/` |

Use the first for an Xcode project or a Swift package. Use the others for a
command-line build.

## Linking

```bash
cc -std=c11 -I include myapp.c lib/libhydra.a \
   $(grep '^-' native-static-libs.txt) -o myapp
```

For one program that runs on both kinds of Mac, join the two libraries first:

```bash
lipo -create \
    libhydra-<v>-aarch64-apple-darwin/lib/libhydra.a \
    libhydra-<v>-x86_64-apple-darwin/lib/libhydra.a \
    -output libhydra.a
cc -std=c11 -arch arm64 -arch x86_64 -I include myapp.c libhydra.a -liconv -o myapp
```

The [CMake lines for Linux](linux.md#cmake) work here too.

## Shared library

A macOS library has its own path written inside, and every program that links to it
looks there. In version 1.0.0 that path is the folder where the library was
built, which does not exist on your Mac. Change it once, before you link, and sign
the file again:

```bash
install_name_tool -id @rpath/libhydra.dylib lib/libhydra.dylib
codesign -f -s - lib/libhydra.dylib
```

Then tell your program where to look:

```bash
cc -std=c11 -I include myapp.c -L lib -lhydra \
   -Wl,-rpath,@executable_path/lib -o myapp
```

`dlopen` and Python's `ctypes` take a path, so they do not need this.

## Xcode

1. Drag `Hydra.xcframework` into the project.
2. Open the target, then **General**, then *Frameworks, Libraries, and Embedded
   Content*. Choose **Do Not Embed**, because it is a static library.
3. Write `import Hydra` in Swift, or `#import <hydra.h>` in Objective-C or C.

[Language bindings](bindings.md#swift) has a complete Swift program.

## Older macOS versions

The archives have the default deployment target of the build machine. For an older
macOS, build it yourself:

```bash
MACOSX_DEPLOYMENT_TARGET=11.0 scripts/build-ffi.sh --target aarch64-apple-darwin
```

## App Sandbox and signing

- **Network:** the app needs `com.apple.security.network.client`. Without it every
  download fails.
- **Files:** a path that the sandbox does not allow gives `HYDRA_ERR_PERMISSION`. For
  a folder that the user chose, call `startAccessingSecurityScopedResource()`, give
  the path to hydra, and stop the access after the last event of the job.
- **Hardened Runtime:** no exception is needed.
- **Notarization:** the static library is part of your program. If you ship
  `libhydra.dylib`, sign it with your Developer ID.

## Certificates

Hydra has its own copy of the Mozilla certificate list. It does not use the
Keychain, so a certificate that you trusted there is not trusted here.

## Downloads in the background

macOS can slow down an app that is not visible. Ask it not to:

```swift
let token = ProcessInfo.processInfo.beginActivity(
    options: [.userInitiated, .idleSystemSleepDisabled],
    reason: "Downloading")
// Run the download.
ProcessInfo.processInfo.endActivity(token)
```
