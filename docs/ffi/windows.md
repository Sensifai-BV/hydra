# libhydra on Windows

## Which archive

| Archive | Use it for |
|---|---|
| `libhydra-<v>-x86_64-pc-windows-msvc.zip` | 64-bit Intel and AMD |
| `libhydra-<v>-aarch64-pc-windows-msvc.zip` | Windows on ARM |

They work with MSVC and clang-cl. They do not work with MinGW. For MinGW,
[build from source](other-platforms.md) with `--target x86_64-pc-windows-gnu`.

The files in `lib/`:

| File | What it is |
|---|---|
| `hydra.lib` | The static library. Your program needs no other file. |
| `hydra.dll` | The shared library. |
| `hydra.dll.lib` | The import library. Link it when you use `hydra.dll`. |

When you use the DLL, define `HYDRA_USE_SHARED` before the include. Do not define it
for the static library:

```c
#define HYDRA_USE_SHARED
#include "hydra.h"
```

## The C runtime

The library is built with the **static** C runtime, `/MT`. It then needs no Visual
C++ Redistributable. Your program must use `/MT` too when it links `hydra.lib`:

```bat
cl /nologo /MT /std:c11 /I include myapp.c lib\hydra.lib ^
   ws2_32.lib userenv.lib ntdll.lib advapi32.lib bcrypt.lib kernel32.lib
```

`native-static-libs.txt` has the exact list for your archive.

With CMake, and the archive unpacked as `libhydra\`:

```cmake
cmake_minimum_required(VERSION 3.16)
project(myapp C)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")   # /MT, not /MD

add_library(hydra STATIC IMPORTED)
set_target_properties(hydra PROPERTIES
    IMPORTED_LOCATION "${CMAKE_SOURCE_DIR}/libhydra/lib/hydra.lib"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_SOURCE_DIR}/libhydra/include")

add_executable(myapp main.c)
target_link_libraries(myapp PRIVATE hydra ws2_32 userenv ntdll advapi32 bcrypt)
```

If your program must use `/MD`, link the DLL, or build the library to match:

```bat
set RUSTFLAGS=-C target-feature=-crt-static
bash scripts/build-ffi.sh --target x86_64-pc-windows-msvc
```

## Paths

`output_path` and `state_path` are UTF-8, not the system code page. Convert a
`wchar_t` path with `WideCharToMultiByte(CP_UTF8, ...)`.

- **Long paths:** a path over 260 characters needs long path support in Windows
  *and* `longPathAware` in the manifest of your program. Otherwise the job fails,
  usually with `HYDRA_ERR_NOT_FOUND` and `os_error` 3.
- **Reserved names:** `CON`, `NUL`, `COM1`, `LPT1` and similar are not usable as file
  names. Hydra does not change a name, so check one that comes from a server.

## Certificates

Hydra has its own copy of the Mozilla certificate list. It does not use the Windows
certificate store, so a company certificate from a group policy is not trusted.

## Ctrl-C

Hydra installs no signal handler. In your `SetConsoleCtrlHandler` function, set a
flag and call `hydra_event_wake`. Then call `hydra_engine_shutdown` in your main
code. It pauses the jobs and saves the state if you set `state_path`. The
[client in the guide](usage.md#a-complete-client) has the other half: it restores
the jobs in the next run.

## Slow writes

An antivirus program that scans the growing file can make the download slow.
Download to a folder that is not scanned, and move the file after
`HYDRA_EVENT_COMPLETED`.
