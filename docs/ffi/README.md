# libhydra: getting started

libhydra is the Hydra download engine as a C library. You give it URLs and a
file path. It downloads the file over several connections, takes bytes from
several mirrors at once, resumes after a stop, and checks a checksum. It is the
engine inside the `hydra` command.

The interface is one header, `hydra.h`, with plain C functions and structs. Any
language that can call C can use it.

## Get the library

Download the archive for your platform from the
[releases page](https://github.com/Sensifai-BV/hydra/releases) and unpack it:

```text
libhydra-<version>-<triple>/
    include/hydra.h            the header
    lib/libhydra.a             the static library (hydra.lib on Windows)
    lib/libhydra.so|.dylib     the shared library (hydra.dll on Windows)
    lib/pkgconfig/hydra.pc     pkg-config file (Linux and macOS)
    native-static-libs.txt     system libraries the static library needs
    docs/  examples/           these guides, and C example programs
```

The Android and Apple archives have a different shape. See
[Android](android.md) and [iOS](ios.md).

Or build it from source with a Rust toolchain. This makes the same archive in
`target/ffi-dist/`:

```bash
git clone https://github.com/Sensifai-BV/hydra
cd hydra
scripts/build-ffi.sh
```

## Your first download

Save this as `first.c`. It is a complete program.

```c
#include <stdio.h>
#include "hydra.h"

/* Print why the last call on this thread failed. */
static void print_error(const char *what)
{
    hydra_error_t e;
    hydra_last_error(&e);
    fprintf(stderr, "%s: %s: %s\n", what, hydra_error_name(e.code),
            e.message.data ? e.message.data : "no detail");
    hydra_error_free(&e);
}

int main(int argc, char **argv)
{
    if (argc != 3) {
        fprintf(stderr, "usage: %s <url> <file>\n", argv[0]);
        return 2;
    }

    /* 1. The header and the library must agree about the struct layout. */
    if (hydra_ffi_abi_version() != HYDRA_FFI_ABI_VERSION) {
        fprintf(stderr, "hydra.h and libhydra do not match\n");
        return 1;
    }

    /* 2. One engine for the whole program. */
    hydra_engine_config_t config;
    HYDRA_ENGINE_CONFIG_INIT(&config);
    hydra_engine_t *engine = hydra_engine_create(&config);
    if (!engine) {
        print_error("engine");
        return 1;
    }

    /* 3. One job for each file. */
    const char *urls[] = { argv[1] };
    hydra_job_config_t job;
    HYDRA_JOB_CONFIG_INIT(&job);
    job.urls = urls;
    job.url_count = 1;
    job.output_path = argv[2];
    job.auto_start = 1;

    hydra_job_id_t id;
    if (hydra_job_create(engine, &job, &id) != HYDRA_OK) {
        print_error("job");
        hydra_engine_destroy(engine);
        return 1;
    }

    /* 4. Read events until the job ends. */
    int result = 1;
    hydra_event_t ev;
    while (hydra_event_wait(engine, HYDRA_WAIT_FOREVER, &ev) == HYDRA_OK) {
        if (ev.kind == HYDRA_EVENT_PROGRESS) {
            printf("%llu of %llu bytes\n",
                   (unsigned long long)ev.progress.bytes_downloaded,
                   (unsigned long long)ev.progress.total_bytes);
        } else if (ev.kind == HYDRA_EVENT_COMPLETED) {
            printf("saved %s\n", argv[2]);
            result = 0;
            break;
        } else if (ev.kind == HYDRA_EVENT_FAILED) {
            fprintf(stderr, "failed: %s (HTTP %d)\n",
                    hydra_error_name(ev.error), (int)ev.http_status);
            break;
        }
    }

    /* 5. Stop, then free everything. */
    hydra_engine_shutdown(engine, 5000);
    hydra_engine_destroy(engine);
    return result;
}
```

## Build and run it

In these commands `H` is the folder you unpacked.

**Static library** (Linux and macOS). The program needs no other file:

```bash
H=./libhydra-<version>-<triple>
cc -std=c11 -I "$H/include" first.c "$H/lib/libhydra.a" \
   $(grep '^-' "$H/native-static-libs.txt") -o first
./first https://example.com/big.iso big.iso
```

**Shared library, Linux:**

```bash
cc -std=c11 -I "$H/include" first.c -L "$H/lib" -lhydra -o first
LD_LIBRARY_PATH="$H/lib" ./first https://example.com/big.iso big.iso
```

**Shared library, macOS.** Set the library's own name first. See
[macOS](macos.md#shared-library) for the reason:

```bash
install_name_tool -id @rpath/libhydra.dylib "$H/lib/libhydra.dylib"
codesign -f -s - "$H/lib/libhydra.dylib"
cc -std=c11 -I "$H/include" first.c -L "$H/lib" -lhydra \
   -Wl,-rpath,"$H/lib" -o first
./first https://example.com/big.iso big.iso
```

**pkg-config.** The bundled `hydra.pc` expects `/usr/local`. Name another
folder with `--define-variable`:

```bash
export PKG_CONFIG_PATH="$H/lib/pkgconfig"
cc -std=c11 first.c \
   $(pkg-config --define-variable=prefix="$H" --cflags --libs hydra) -o first
```

**Windows**, in a Visual Studio developer prompt:

```bat
cl /nologo /MT /std:c11 /I include first.c lib\hydra.lib ^
   ws2_32.lib userenv.lib ntdll.lib advapi32.lib bcrypt.lib kernel32.lib
```

There is a CMake package file only in the Android archive. For other platforms
the [Linux](linux.md#cmake) and [Windows](windows.md) pages have a few lines of
CMake you can copy.

## Six rules

1. Start each config struct with `HYDRA_ENGINE_CONFIG_INIT` or
   `HYDRA_JOB_CONFIG_INIT`. A struct set to zero by hand is refused.
2. Free what hydra gives you with the matching `hydra_*_free`, never with
   `free()`.
3. Strings you pass in are copied. You can free them when the call returns.
4. Read events in one place. Each event is delivered once.
5. Check the return code. `HYDRA_ERR_AGAIN` means "nothing yet" and is not a
   failure.
6. Call `hydra_engine_destroy` last, when no other thread is using the engine.

## Where to go next

| Page | Read it for |
|---|---|
| [Using the engine](usage.md) | A full client, the job life cycle, events, errors, memory, threads and saving state |
| [Recipes](recipes.md) | Mirrors, checksums, headers, login, proxy, limits, logging, and what is not supported |
| [Reference](reference.md) | Every function, struct field, constant and default |
| [Troubleshooting](troubleshooting.md) | Link errors, failed jobs and jobs that do not resume |
| [Language bindings](bindings.md) | Python, Go, Swift, C++, C#, Dart and Zig |
| [ABI specification](ABI.md) | What stays the same between versions |

Platform pages: [Linux](linux.md), [macOS](macos.md), [Windows](windows.md),
[Android](android.md), [iOS](ios.md), [other platforms](other-platforms.md).

## License

libhydra is **MIT OR Apache-2.0**. The `hydra` command is GPL-3.0-or-later, but
the library contains no GPL code, so you can link it into a closed program. See
[LICENSING.md](../../LICENSING.md). Ship the notices from
`THIRD-PARTY-NOTICES.md` with your program.
