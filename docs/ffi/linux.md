# libhydra on Linux

[Getting started](README.md#build-and-run-it) has the basic commands. This page
has what is special on Linux.

## Which archive

| Archive | Use it for |
|---|---|
| `libhydra-<v>-x86_64-unknown-linux-gnu` | Common x86-64 distributions |
| `libhydra-<v>-aarch64-unknown-linux-gnu` | 64-bit ARM servers and boards |
| `libhydra-<v>-armv7-unknown-linux-gnueabihf` | 32-bit ARM with hardware float |
| `libhydra-<v>-x86_64-unknown-linux-musl` | Alpine, and programs that must not depend on the system's glibc |
| `libhydra-<v>-aarch64-unknown-linux-musl` | The same on 64-bit ARM |

A program that uses a glibc archive does not start on a system with an older glibc
than the one it was built with. Use musl if you do not know the target system.

## Linking

The static library needs a few system libraries. The file
`native-static-libs.txt` in the archive lists them:

```bash
cc -std=c11 -I include myapp.c lib/libhydra.a \
   $(grep '^-' native-static-libs.txt) -o myapp
```

With pkg-config, after you copy the files to `/usr/local`:

```bash
sudo cp include/hydra.h /usr/local/include/
sudo cp lib/libhydra.a lib/libhydra.so /usr/local/lib/
sudo mkdir -p /usr/local/lib/pkgconfig
sudo cp lib/pkgconfig/hydra.pc /usr/local/lib/pkgconfig/
sudo ldconfig

cc myapp.c $(pkg-config --cflags --libs hydra) -o myapp
```

This uses the shared library. `--static` adds the system libraries, but the linker
still takes `libhydra.so` when it is in the same folder. For a static program, name
`libhydra.a` as above, or do not copy `libhydra.so`.

### CMake

Unpack the archive as `libhydra/` next to your `CMakeLists.txt`:

```cmake
cmake_minimum_required(VERSION 3.16)
project(myapp C)

add_library(hydra STATIC IMPORTED)
set_target_properties(hydra PROPERTIES
    IMPORTED_LOCATION "${CMAKE_SOURCE_DIR}/libhydra/lib/libhydra.a"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_SOURCE_DIR}/libhydra/include")

# The system libraries are different for glibc, musl and macOS.
file(STRINGS "${CMAKE_SOURCE_DIR}/libhydra/native-static-libs.txt" libs
     REGEX "^-")
separate_arguments(libs UNIX_COMMAND "${libs}")

add_executable(myapp main.c)
target_link_libraries(myapp PRIVATE hydra ${libs})
```

This works on macOS too.

### Shared library

The program must find `libhydra.so` when it starts. Set a variable, or write the
folder into the program:

```bash
LD_LIBRARY_PATH=$PWD/libhydra/lib ./myapp

cc myapp.c -Ilibhydra/include -Llibhydra/lib -lhydra \
   -Wl,-rpath,'$ORIGIN/../lib' -o myapp
```

## Certificates

Hydra has its own copy of the Mozilla certificate list. It does not read
`/etc/ssl/certs` and does not use OpenSSL.

- It works in a container without a certificate package.
- A private CA that you added to the system is **not** trusted, and you cannot add
  one. For a test you can set `allow_insecure_tls`, which turns the check off.

## Containers

With the musl archive you can build an image that has only your program:

```dockerfile
FROM alpine:3 AS build
RUN apk add --no-cache gcc musl-dev
COPY libhydra /libhydra
COPY myapp.c .
RUN cc -static -std=c11 -I/libhydra/include myapp.c /libhydra/lib/libhydra.a \
      $(grep '^-' /libhydra/native-static-libs.txt) -o /myapp

FROM scratch
COPY --from=build /myapp /myapp
VOLUME /data
ENTRYPOINT ["/myapp"]
```

Names are looked up with `/etc/resolv.conf` and `/etc/hosts`. Docker adds both.
Another runtime may not, and then no host name resolves.

## Services

- Create one engine at the start and keep it.
- Set `state_path` to a file under `StateDirectory=`.
- On `SIGTERM`, set a flag. In your main code, call `hydra_engine_shutdown`, which
  also saves the state. Do not call hydra inside the signal handler.
- Each connection is one socket. The most is `max_jobs` × `max_connections`, 32 by
  default. If you raise them a lot, raise `LimitNOFILE` too.
