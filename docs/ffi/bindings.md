# Language bindings

Any language that can call C can use libhydra. This page has complete programs in
[Python](#python), [Go](#go), [Swift](#swift) and [C++](#c), and the first steps for
[C#](#c-1), [Dart](#dart-and-flutter) and [Zig](#zig). For Kotlin and Java, see
[Android](android.md).

A binding needs only `hydra.h` and a library from a
[release](https://github.com/Sensifai-BV/hydra/releases). It does not need Rust or
this repository.

## Checklist

1. Compare `hydra_ffi_abi_version()` with the version you wrote the binding for.
   Refuse to load when they differ.
2. Create config structs with the init functions, and pass the size of your own
   struct. Never start from zeros.
3. Declare every field of a struct in the right order and check the size when the
   module loads. A wrong field gives wrong numbers, not an error.
4. Keep input strings alive until the call returns. After that you can free them.
5. Free results with the matching `hydra_*_free`, and never with `free()`.
6. Read events on **one** thread of your own, and build your channel, stream or
   iterator on `hydra_event_wait`. Do not use the event callback for this.
7. Handle three results of `hydra_event_wait`: an event, `HYDRA_ERR_AGAIN` (wait
   again) and `HYDRA_ERR_SHUTDOWN` (stop).
8. Read `hydra_last_error()` on the same thread as the failed call. In a language
   that moves work between threads, such as Go, lock the thread for both calls.
9. Before `hydra_engine_destroy`, call `hydra_engine_shutdown` and wait for the
   event thread to end.
10. Give the job id to the user of your binding as a number.

The sizes on a 64-bit system:

| Struct | Bytes | Struct | Bytes |
|---|---|---|---|
| `hydra_engine_config_t` | 104 | `hydra_error_t` | 32 |
| `hydra_job_config_t` | 160 | `hydra_string_t` | 16 |
| `hydra_event_t` | 120 | `hydra_header_t` | 16 |
| `hydra_progress_t` | 72 | `hydra_proxy_config_t` | 32 |
| `hydra_job_snapshot_t` | 176 | `hydra_checksum_t` | 24 |
| `hydra_metrics_t` | 80 | `hydra_runtime_policy_t` | 16 |

## Python

This uses `ctypes`, which is part of Python, and the shared library. Save it as
`download.py` and run it with
`python3 download.py ./lib/libhydra.so <url> <file>`.

```python
import ctypes
import sys
from ctypes import (POINTER, Structure, byref, c_char_p, c_int32, c_size_t,
                    c_uint8, c_uint16, c_uint32, c_uint64, c_void_p, sizeof)

ABI_VERSION = 1
OK, ERR_AGAIN, ERR_SHUTDOWN = 0, 5, 19
PROGRESS, COMPLETED, FAILED, CANCELLED = 4, 11, 12, 13


class String(Structure):
    _fields_ = [("data", c_char_p), ("len", c_size_t)]


class Error(Structure):
    _fields_ = [("code", c_uint32), ("os_error", c_int32),
                ("http_status", c_int32), ("message", String)]


class EngineConfig(Structure):
    _fields_ = [("size", c_uint32), ("version", c_uint32), ("max_jobs", c_uint32),
                ("max_connections", c_uint32), ("max_retries", c_uint32),
                ("progress_interval_ms", c_uint32),
                ("event_queue_capacity", c_uint32), ("worker_threads", c_uint32),
                ("max_bytes_per_second", c_uint64),
                ("adaptive_concurrency", c_uint8), ("range_stealing", c_uint8),
                ("allow_insecure_tls", c_uint8), ("reserved0", c_uint8),
                ("network_policy", c_uint32), ("power_mode", c_uint32),
                ("state_path", c_char_p), ("user_agent", c_char_p),
                ("reserved", c_uint8 * 32)]


class Checksum(Structure):
    _fields_ = [("algorithm", c_uint32), ("reserved", c_uint32),
                ("digest", POINTER(c_uint8)), ("digest_len", c_size_t)]


class JobConfig(Structure):
    _fields_ = [("size", c_uint32), ("version", c_uint32),
                ("urls", POINTER(c_char_p)), ("url_count", c_size_t),
                ("output_path", c_char_p), ("headers", c_void_p),
                ("header_count", c_size_t), ("username", c_char_p),
                ("password", c_char_p), ("proxy", c_void_p),
                ("checksum", Checksum), ("max_connections", c_uint32),
                ("max_retries", c_uint32), ("priority", c_uint32),
                ("reserved0", c_uint32), ("max_bytes_per_second", c_uint64),
                ("resume", c_uint8), ("adaptive", c_uint8),
                ("auto_start", c_uint8), ("reserved1", c_uint8),
                ("reserved", c_uint8 * 32)]


class Progress(Structure):
    _fields_ = [("bytes_downloaded", c_uint64), ("total_bytes", c_uint64),
                ("bytes_per_second", c_uint64),
                ("average_bytes_per_second", c_uint64), ("eta_seconds", c_uint64),
                ("active_connections", c_uint32), ("active_sources", c_uint32),
                ("completed_ranges", c_uint32), ("total_ranges", c_uint32),
                ("retry_count", c_uint64), ("stall_count", c_uint64)]


class Event(Structure):
    _fields_ = [("kind", c_uint32), ("state", c_uint32), ("job_id", c_uint64),
                ("progress", Progress), ("error", c_uint32),
                ("http_status", c_int32), ("os_error", c_int32),
                ("reserved", c_uint32), ("timestamp_ms", c_uint64),
                ("dropped_events", c_uint64)]


for struct, size in ((String, 16), (Error, 32), (EngineConfig, 104),
                     (Checksum, 24), (JobConfig, 160), (Progress, 72), (Event, 120)):
    if sizeof(struct) != size:
        raise ImportError(f"{struct.__name__} does not match hydra.h")


def load(path):
    lib = ctypes.CDLL(path)
    if lib.hydra_ffi_abi_version() != ABI_VERSION:
        raise ImportError("this library has another ABI version")
    # Without argtypes, ctypes cuts pointers and 64-bit ids to 32 bits.
    lib.hydra_error_name.argtypes = [c_uint32]
    lib.hydra_error_name.restype = c_char_p
    lib.hydra_last_error.argtypes = [POINTER(Error)]
    lib.hydra_error_free.argtypes = [POINTER(Error)]
    lib.hydra_error_free.restype = None
    lib.hydra_engine_config_init.argtypes = [POINTER(EngineConfig), c_uint32]
    lib.hydra_job_config_init.argtypes = [POINTER(JobConfig), c_uint32]
    lib.hydra_engine_create.argtypes = [POINTER(EngineConfig)]
    lib.hydra_engine_create.restype = c_void_p
    lib.hydra_engine_shutdown.argtypes = [c_void_p, c_uint32]
    lib.hydra_engine_destroy.argtypes = [c_void_p]
    lib.hydra_engine_destroy.restype = None
    lib.hydra_job_create.argtypes = [c_void_p, POINTER(JobConfig), POINTER(c_uint64)]
    lib.hydra_event_wait.argtypes = [c_void_p, c_uint32, POINTER(Event)]
    return lib


class HydraError(Exception):
    pass


class Engine:
    def __init__(self, lib, state_path=None):
        self.lib = lib
        config = EngineConfig()
        self._check(lib.hydra_engine_config_init(byref(config), sizeof(config)))
        if state_path:
            config.state_path = state_path.encode()
        self.handle = lib.hydra_engine_create(byref(config))
        if not self.handle:
            self._raise()

    def _raise(self):
        error = Error()
        self.lib.hydra_last_error(byref(error))
        name = self.lib.hydra_error_name(error.code).decode()
        text = (error.message.data or b"").decode()
        self.lib.hydra_error_free(byref(error))
        raise HydraError(f"{name}: {text}")

    def _check(self, code):
        if code != OK:
            self._raise()

    def download(self, urls, path):
        job = JobConfig()
        self._check(self.lib.hydra_job_config_init(byref(job), sizeof(job)))
        job.urls = (c_char_p * len(urls))(*[u.encode() for u in urls])
        job.url_count = len(urls)
        job.output_path = path.encode()
        job.auto_start = 1
        job_id = c_uint64()
        self._check(self.lib.hydra_job_create(self.handle, byref(job), byref(job_id)))
        return job_id.value

    def events(self):
        """Yield events until the engine shuts down. Use it in one place."""
        while True:
            event = Event()
            # The short wait lets Python handle Ctrl-C.
            code = self.lib.hydra_event_wait(self.handle, 250, byref(event))
            if code == OK:
                yield event
            elif code == ERR_SHUTDOWN:
                return
            elif code != ERR_AGAIN:
                self._raise()

    def close(self):
        if self.handle:
            self.lib.hydra_engine_shutdown(self.handle, 5000)
            self.lib.hydra_engine_destroy(self.handle)
            self.handle = None

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


def main():
    library, url, path = sys.argv[1:4]
    with Engine(load(library)) as engine:
        job = engine.download([url], path)
        for event in engine.events():
            if event.job_id != job:
                continue
            if event.kind == PROGRESS:
                print(event.progress.bytes_downloaded, "of", event.progress.total_bytes)
            elif event.kind == COMPLETED:
                print("saved", path)
                return 0
            elif event.kind in (FAILED, CANCELLED):
                name = engine.lib.hydra_error_name(event.error).decode()
                print("failed:", name, "HTTP", event.http_status)
                return 1


if __name__ == "__main__":
    sys.exit(main())
```

`ctypes` releases the GIL during a call, so a wait does not stop other Python
threads.

## Go

Set the paths in the two `#cgo` lines. On Linux, use
`-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`, or what `native-static-libs.txt` says.

```go
package main

/*
#cgo CFLAGS: -I${SRCDIR}/include
#cgo darwin LDFLAGS: ${SRCDIR}/lib/libhydra.a -liconv -lm
#cgo linux LDFLAGS: ${SRCDIR}/lib/libhydra.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc
#include <stdlib.h>
#include "hydra.h"
*/
import "C"

import (
	"errors"
	"fmt"
	"os"
	"runtime"
	"unsafe"
)

type Event struct {
	Kind        uint32
	JobID       uint64
	Done, Total uint64
	Err         error // set for a failed job
}

type Engine struct {
	h      *C.hydra_engine_t
	events chan Event
}

// call runs one hydra call and reads its error on the same OS thread.
func call(f func() C.hydra_error_code_t) error {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if f() == C.HYDRA_OK {
		return nil
	}
	return lastError()
}

func lastError() error {
	var e C.hydra_error_t
	C.hydra_last_error(&e)
	defer C.hydra_error_free(&e)
	return fmt.Errorf("%s: %s", C.GoString(C.hydra_error_name(e.code)),
		C.GoString(e.message.data))
}

func New(statePath string) (*Engine, error) {
	if C.hydra_ffi_abi_version() != C.HYDRA_FFI_ABI_VERSION {
		return nil, errors.New("hydra.h and libhydra do not match")
	}
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()

	var cfg C.hydra_engine_config_t
	C.hydra_engine_config_init(&cfg, C.uint32_t(unsafe.Sizeof(cfg)))
	if statePath != "" {
		p := C.CString(statePath)
		defer C.free(unsafe.Pointer(p)) // hydra has its own copy by then
		cfg.state_path = p
	}
	h := C.hydra_engine_create(&cfg)
	if h == nil {
		return nil, lastError()
	}
	e := &Engine{h: h, events: make(chan Event, 64)}
	go e.read()
	return e, nil
}

// read is the only goroutine that takes events.
func (e *Engine) read() {
	defer close(e.events)
	for {
		var ev C.hydra_event_t
		switch C.hydra_event_wait(e.h, C.HYDRA_WAIT_FOREVER, &ev) {
		case C.HYDRA_OK:
			out := Event{
				Kind:  uint32(ev.kind),
				JobID: uint64(ev.job_id),
				Done:  uint64(ev.progress.bytes_downloaded),
				Total: uint64(ev.progress.total_bytes),
			}
			if ev.kind == C.HYDRA_EVENT_FAILED {
				out.Err = fmt.Errorf("%s (HTTP %d)",
					C.GoString(C.hydra_error_name(ev.error)), int(ev.http_status))
			}
			e.events <- out
		case C.HYDRA_ERR_AGAIN:
		default:
			return // HYDRA_ERR_SHUTDOWN
		}
	}
}

// Events is closed after Close. Keep reading it, or the engine's events wait.
func (e *Engine) Events() <-chan Event { return e.events }

func (e *Engine) Download(url, path string) (uint64, error) {
	cURL, cPath := C.CString(url), C.CString(path)
	defer C.free(unsafe.Pointer(cURL))
	defer C.free(unsafe.Pointer(cPath))

	// cgo does not allow a Go array of C pointers here, so make it in C.
	urls := (**C.char)(C.malloc(C.size_t(unsafe.Sizeof(cURL))))
	defer C.free(unsafe.Pointer(urls))
	*urls = cURL

	var job C.hydra_job_config_t
	C.hydra_job_config_init(&job, C.uint32_t(unsafe.Sizeof(job)))
	job.urls = urls
	job.url_count = 1
	job.output_path = cPath
	job.auto_start = 1

	var id C.hydra_job_id_t
	err := call(func() C.hydra_error_code_t {
		return C.hydra_job_create(e.h, &job, &id)
	})
	return uint64(id), err
}

func (e *Engine) Close() {
	C.hydra_engine_shutdown(e.h, 5000)
	for range e.events { // wait until the reader has ended
	}
	C.hydra_engine_destroy(e.h)
}

func main() {
	engine, err := New("")
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	defer engine.Close()

	id, err := engine.Download(os.Args[1], os.Args[2])
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return
	}
	for ev := range engine.Events() {
		if ev.JobID != id {
			continue
		}
		switch ev.Kind {
		case C.HYDRA_EVENT_PROGRESS:
			fmt.Println(ev.Done, "of", ev.Total)
		case C.HYDRA_EVENT_COMPLETED:
			fmt.Println("saved", os.Args[2])
			return
		case C.HYDRA_EVENT_FAILED:
			fmt.Println("failed:", ev.Err)
			return
		}
	}
}
```

Do not use the event callback with cgo. It would run Go code on a thread that Go
does not own.

## Swift

The Apple archive lets you write `import Hydra`. See [iOS](ios.md) and
[macOS](macos.md) for the setup.

In Swift, a function that returns a code gives a `UInt32`, but the constants are
enum values. Compare with `.rawValue`. A field such as `ev.kind` is a `UInt32` too.

```swift
import Foundation
import Hydra

struct HydraError: Error, CustomStringConvertible {
    let description: String

    /// The last failure on this thread.
    static func last() -> HydraError {
        var e = hydra_error_t()
        _ = hydra_last_error(&e)
        defer { hydra_error_free(&e) }
        let name = String(cString: hydra_error_name(e.code))
        let text = e.message.data.map { String(cString: $0) } ?? ""
        return HydraError(description: "\(name): \(text)")
    }
}

final class Engine {
    let handle: OpaquePointer
    let events: AsyncStream<hydra_event_t>
    private let ended = DispatchSemaphore(value: 0)

    init(statePath: String? = nil) throws {
        var config = hydra_engine_config_t()
        _ = hydra_engine_config_init(
            &config, UInt32(MemoryLayout<hydra_engine_config_t>.size))

        let path = statePath.map { strdup($0)! }
        defer { free(path) }                   // hydra has its own copy by then
        config.state_path = path.map { UnsafePointer($0) }
        guard let handle = hydra_engine_create(&config) else {
            throw HydraError.last()
        }
        self.handle = handle

        // One thread reads the queue until the engine shuts down.
        let (stream, continuation) = AsyncStream<hydra_event_t>.makeStream()
        events = stream
        let ended = self.ended
        Thread.detachNewThread {
            var ev = hydra_event_t()
            while true {
                let code = hydra_event_wait(handle, UInt32.max, &ev)
                if code == HYDRA_OK.rawValue {
                    continuation.yield(ev)
                } else if code != HYDRA_ERR_AGAIN.rawValue {
                    break                      // HYDRA_ERR_SHUTDOWN
                }
            }
            continuation.finish()
            ended.signal()
        }
    }

    func download(_ url: String, to path: String) throws -> hydra_job_id_t {
        var job = hydra_job_config_t()
        _ = hydra_job_config_init(
            &job, UInt32(MemoryLayout<hydra_job_config_t>.size))
        var id: hydra_job_id_t = 0
        let code = url.withCString { cURL in
            path.withCString { cPath in
                withUnsafePointer(to: Optional(cURL)) { urls in
                    job.urls = urls
                    job.url_count = 1
                    job.output_path = cPath
                    job.auto_start = 1
                    return hydra_job_create(handle, &job, &id)
                }
            }
        }
        guard code == HYDRA_OK.rawValue else { throw HydraError.last() }
        return id
    }

    /// Blocks for up to 5 seconds. Call it once, and not on the main thread.
    func close() {
        _ = hydra_engine_shutdown(handle, 5000)
        ended.wait()
        hydra_engine_destroy(handle)
    }
}

let engine = try Engine()
let id = try engine.download(CommandLine.arguments[1], to: CommandLine.arguments[2])
loop: for await ev in engine.events where ev.job_id == id {
    switch ev.kind {
    case HYDRA_EVENT_PROGRESS.rawValue:
        print(ev.progress.bytes_downloaded, "of", ev.progress.total_bytes)
    case HYDRA_EVENT_COMPLETED.rawValue:
        print("saved")
        break loop
    case HYDRA_EVENT_FAILED.rawValue:
        print("failed:", String(cString: hydra_error_name(ev.error)), ev.http_status)
        break loop
    default:
        break
    }
}
engine.close()
```

## C++

The header works in C++11 and later. A small class makes sure that everything is
freed:

```cpp
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include "hydra.h"

class HydraError : public std::runtime_error {
public:
    HydraError() : std::runtime_error(last()) {}
private:
    static std::string last() {
        hydra_error_t e;
        hydra_last_error(&e);
        std::string text = hydra_error_name(e.code);
        if (e.message.data) {
            text += ": ";
            text += e.message.data;
        }
        hydra_error_free(&e);
        return text;
    }
};

struct EngineDeleter {
    void operator()(hydra_engine_t *e) const {
        hydra_engine_shutdown(e, 5000);
        hydra_engine_destroy(e);
    }
};
using Engine = std::unique_ptr<hydra_engine_t, EngineDeleter>;

/* Frees a snapshot at the end of the scope. */
struct Snapshot : hydra_job_snapshot_t {
    Snapshot(hydra_engine_t *engine, hydra_job_id_t id) {
        if (hydra_job_get_snapshot(engine, id, this) != HYDRA_OK) {
            throw HydraError();
        }
    }
    ~Snapshot() { hydra_job_snapshot_free(this); }
    Snapshot(const Snapshot &) = delete;
    Snapshot &operator=(const Snapshot &) = delete;
};

int main(int argc, char **argv) {
    if (argc != 3) {
        return 2;
    }
    try {
        hydra_engine_config_t config;
        HYDRA_ENGINE_CONFIG_INIT(&config);
        Engine engine(hydra_engine_create(&config));
        if (!engine) {
            throw HydraError();
        }

        const char *urls[] = {argv[1]};
        hydra_job_config_t job;
        HYDRA_JOB_CONFIG_INIT(&job);
        job.urls = urls;
        job.url_count = 1;
        job.output_path = argv[2];
        job.auto_start = 1;
        hydra_job_id_t id;
        if (hydra_job_create(engine.get(), &job, &id) != HYDRA_OK) {
            throw HydraError();
        }

        hydra_event_t ev;
        while (hydra_event_wait(engine.get(), HYDRA_WAIT_FOREVER, &ev) == HYDRA_OK) {
            if (ev.kind == HYDRA_EVENT_COMPLETED) {
                std::cout << "saved " << argv[2] << "\n";
                return 0;
            }
            if (ev.kind == HYDRA_EVENT_FAILED) {
                Snapshot s(engine.get(), id);
                std::cerr << "failed: " << s.error_message.data << "\n";
                return 1;
            }
        }
    } catch (const HydraError &e) {
        std::cerr << e.what() << "\n";
    }
    return 1;
}
```

## C#

Declare the functions and structs with P/Invoke. Put `hydra.dll`, `libhydra.so` or
`libhydra.dylib` next to your program.

```csharp
using System.Runtime.InteropServices;

[StructLayout(LayoutKind.Sequential)]
internal struct Progress
{
    public ulong BytesDownloaded, TotalBytes, BytesPerSecond, AverageBytesPerSecond, EtaSeconds;
    public uint ActiveConnections, ActiveSources, CompletedRanges, TotalRanges;
    public ulong RetryCount, StallCount;
}

[StructLayout(LayoutKind.Sequential)]
internal struct Event
{
    public uint Kind, State;
    public ulong JobId;
    public Progress Progress;
    public uint Error;
    public int HttpStatus, OsError;
    public uint Reserved;
    public ulong TimestampMs, DroppedEvents;
}

internal static class Native
{
    private const string Lib = "hydra";

    [DllImport(Lib, CallingConvention = CallingConvention.Cdecl)]
    internal static extern uint hydra_ffi_abi_version();

    [DllImport(Lib, CallingConvention = CallingConvention.Cdecl)]
    internal static extern uint hydra_event_wait(IntPtr engine, uint timeoutMs, out Event ev);
}
```

- Check `Marshal.SizeOf<Progress>() == 72` and `Marshal.SizeOf<Event>() == 120`
  when the program starts.
- Declare the text fields of the config structs as `IntPtr` and fill them with
  `Marshal.StringToCoTaskMemUTF8`. Free them after the call.
- Read events on a `Thread` of your own, not in a `Task`. The wait would hold a
  thread of the pool.
- `out Event` is a plain copy, so there is nothing to free.

## Dart and Flutter

Make the declarations from `hydra.h` with
[`ffigen`](https://pub.dev/packages/ffigen). Then open the library:

```dart
import 'dart:ffi';
import 'dart:io';

final DynamicLibrary hydra = Platform.isIOS
    ? DynamicLibrary.process() // linked into the app
    : DynamicLibrary.open(switch (Platform.operatingSystem) {
        'windows' => 'hydra.dll',
        'macos' => 'libhydra.dylib',
        _ => 'libhydra.so',
      });

final int Function() abiVersion = hydra
    .lookupFunction<Uint32 Function(), int Function()>('hydra_ffi_abi_version');
```

`hydra_event_wait` blocks, so never call it in the main isolate. Start another
isolate for it, and send the events over a `SendPort`. An engine pointer can go to
the other isolate as a number, with `pointer.address`.

On Android the `.so` file goes into `jniLibs`. On iOS the library is static, so the
linker removes functions that nothing calls. Keep them with `-force_load` or
`-u _hydra_engine_create` and so on in *Other Linker Flags*.

## Zig

Zig reads the header directly:

```zig
const c = @cImport({
    @cInclude("hydra.h");
});
```

Macros that call functions do not translate, so call the init function yourself:

```zig
var config: c.hydra_engine_config_t = undefined;
_ = c.hydra_engine_config_init(&config, @sizeOf(c.hydra_engine_config_t));
```

## Test your binding

Copy the steps of `examples/abi_smoke.c` from the archive (in the repository,
[`examples/ffi-c/abi_smoke.c`](../../examples/ffi-c/abi_smoke.c)). It checks the
version, the config structs, create and destroy, the refused calls and every free
function. It needs no network.

Then create and destroy the engine many times, take many snapshots, and watch the
memory of the process.
