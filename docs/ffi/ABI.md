# The libhydra ABI

This page is the specification of the C ABI: what the declarations in
[`hydra.h`](../../include/hydra.h) promise, and what may change. To learn how to
use the library, start with [getting started](README.md) and
[using the engine](usage.md).

**The current ABI version is 1.**

In short:

- A program built with an older `hydra.h` keeps working with a newer library that
  has the same ABI version. You do not have to rebuild it.
- The other way round is not promised. A newer header can name functions that an
  older library does not have.
- The library version (`1.0.0`) and the ABI version (`1`) are independent. The
  library version tells you which features exist. The ABI version tells you the
  layout.
- The [experimental parts](#experimental-parts) are the exception. They can change
  inside ABI 1.

## 1. Design principles

When two of these disagree, the first one in the list wins.

1. **Stable binary interface.** Old programs keep working with new libraries.
2. **One owner for all memory.** Each allocation has one owner and one function
   that frees it.
3. **No panics outside.** An internal failure becomes `HYDRA_ERR_INTERNAL`. It never
   unwinds into your code.
4. **No runtime needed.** The engine has its own threads. Your program needs no
   event loop, no async runtime and no special thread.
5. **Thread safety.** Every call is safe from any thread. The one exception is
   `hydra_engine_destroy`.
6. **Bounded events.** The event queue has a fixed limit and clear rules for what is
   dropped.
7. **Easy to call from other languages.** Opaque handles, integer ids, integers of
   a fixed size, UTF-8 and return codes. No callback is required.
8. **The same on every platform.** One header, one layout and one behavior.

## 2. Two products

| | `hydra` | `libhydra` |
|---|---|---|
| What | the command | the library |
| License | GPL-3.0-or-later | MIT OR Apache-2.0 |
| Version | its own | its own |

The library must never depend on the command. Rust links statically, so such a
dependency would put GPL code into every program that uses the library. See
[LICENSING.md](../../LICENSING.md).

The library is a thin layer over two Rust crates: `hya-core`, which plans the
ranges, and `hya-net`, which does the network work. Neither is visible in the ABI.

## 3. The ABI 1 stability policy

This is a promise, and [automatic checks](#6-compatibility-testing) enforce it.

### 3.1 What is frozen

As long as the ABI version is 1:

- A field never moves, never changes its size and never changes its meaning.
- An enum value never changes and is never used again for something else.
- An exported function never disappears and never changes its signature.
- The rules about who frees what never change.
- The size, alignment and packing of a struct never change, except as below.

### 3.2 What may be added

| Addition | Allowed | Why |
|---|---|---|
| A new function | yes | An old program does not call it. |
| A new enum value, with a number never used before | yes | It is never sent to a program that cannot know it. |
| A new field at the end of `hydra_engine_config_t` or `hydra_job_config_t` | yes | These structs carry their own size. |
| A new field in any other struct | **no** | The caller allocates it, so the library would write past its end. |
| A new struct type | yes | Nothing uses it yet. |
| A use for a `reserved` byte | yes | You set it to 0, so 0 keeps the old behavior. |

**How the two config structs can grow.** Both start with `size`, which is the size
of the struct in *your* header. The init macros set it. The library reads at most
that many bytes and uses the default for everything after them. If your header is
newer than the library, the init call sets the fields that the library does not
know to 0, and 0 always means the default.

**Enum values that you pass in** are checked. An unknown value gives
`HYDRA_ERR_INVALID_ARGUMENT`.

### 3.3 What needs ABI 2

- moving, resizing or removing a field;
- a new number for an enum value, or a new use for an old number;
- a new meaning for a field or an enum value;
- removing a function, or changing its signature;
- changing who frees what;
- changing the thread safety of a call;
- changing the drop rules or the order of events;
- making a struct larger that does not carry its size.

`HYDRA_FFI_ABI_VERSION` then becomes 2. The frozen layout of ABI 1 stays in the
repository.

### 3.4 The check at startup

Do this before any other call. A binding does it when it loads:

```c
if (hydra_ffi_abi_version() != HYDRA_FFI_ABI_VERSION) {
    fprintf(stderr, "hydra.h and libhydra do not match\n");
    exit(EXIT_FAILURE);
}
```

## 4. The contract

[Using the engine](usage.md) shows these rules in practice.

### Ownership

Hydra frees the memory that hydra allocated, through the matching `*_free`
function and **never** through `free()`. The library may not share an allocator
with your program, and on Windows it may not share a C runtime.

Strings and arrays that you pass in are borrowed for that call only. Hydra copies
what it needs. Every `*_free` function accepts an empty value.

### Encoding

Every string is UTF-8. Text from you that is not UTF-8 gives
`HYDRA_ERR_INVALID_ARGUMENT`. It is never changed to fit.

### Language baseline

C11 or C++11, or later. An older C compiler works too, because the header then
uses another form for its layout checks. MSVC compiles a `.c` file in such a mode
unless you give it `/std:c11`.

### Enum representation

Every enum value is a `uint32_t`. In C++ and C23 the type is a real enum of that
size. In C11 and C17 the type *is* `uint32_t`.

A field that hydra writes has the enum type, such as `kind` in an event. A field
that hydra reads from you is a plain `uint32_t` and is checked, because you can
put any number in it.

### Errors

Every call that can fail returns `hydra_error_code_t`. The detail is kept for each
thread and read with `hydra_last_error()`. The next hydra call on that thread
clears it. Use the code in your logic, never the message.

`HYDRA_ERR_AGAIN` is not a failure. It means that there is nothing to report now.

### Threads

| | |
|---|---|
| engine and job calls | safe from any thread |
| event calls | safe from any thread, but meant for one reader |
| `hydra_engine_destroy` | must not run at the same time as any other call on that engine |
| event callback | runs after hydra has released its locks |
| log callback | runs while the log callback is locked |

A callback runs on an engine thread, or on your thread inside the hydra call that
caused it. It must return fast and must not call hydra.

When `hydra_engine_set_log_callback(engine, NULL, ...)` returns, no log callback is
running. For the event callback there is no such promise.

`hydra_engine_destroy` waits a limited time. A callback that is still running after
that ends on its own thread. Hydra keeps its own memory alive for it, but
`user_data` is yours and must live until the callback returns.

`user_data` is never read and never freed by hydra.

### Bytes

File data never crosses the ABI. Hydra writes it to the file, so memory use does
not grow with the size of the file.

### Credentials

Passwords, proxy passwords and the `Authorization`, `Proxy-Authorization` and
`Cookie` headers never appear in a snapshot, an event, an error message, a log
line, the counters or the state file. A login inside a URL is taken out of it when
you create the job.

The user name is in the state file, and so is the rest of the URL. A token in the
query part of a URL is not removed.

### Rate limits

| Engine limit | Job limit | The job moves at |
|---|---|---|
| 0 | 0 | full speed |
| 0 | set | at most the job limit |
| set | 0 | its share of the engine limit |
| set | set | the lower of the two |

The engine limit is for all jobs together. Both limits can change during a
download.

### Destinations

In this version a destination is a file path. A later version can add other kinds,
such as a content URI on Android. The path will keep working.

### Persistence

The state file is written to a temporary file and then renamed, so you never see
half of one. It is not forced to the disk with `fsync`. After a sudden power loss
you can get the version before the last one.

The format of the file is private and can change. Use only the API to read it.

### Job identity

A job is a `uint64_t`. The number stays the same when the program restarts and
restores the state file.

### Experimental parts

These can change inside ABI 1:

- `hydra_job_get_sources`, `hydra_source_info_t` and `hydra_source_array_t`;
- `hydra_event_set_callback`.

Everything else is stable.

## 5. The event queue

The queue is the main way to learn what happens. The callback is an extra. Go, the
JVM, .NET, Swift and Python all have different rules for a call that comes from a
foreign thread. With a queue, you call hydra from your own thread, and no such rule
matters.

### Bounds and drops

- Progress events are merged. At most one waits for each job, and a newer one
  replaces it.
- `COMPLETED`, `FAILED`, `CANCELLED` and `ENGINE_SHUTDOWN` are **never dropped**.
- When the queue is full, the oldest of the other events is dropped, and
  `dropped_events` counts it.

### Ordering

The order is guaranteed within one job, and only there:

```text
JOB_CREATED, then JOB_QUEUED, then JOB_STARTED

after JOB_STARTED, where they occur:
    RESOLVED        at most once in each try
    PROGRESS        only after RESOLVED
    RETRYING        between two tries
    STALLED         any time
    SOURCE_CHANGED  any time
    VERIFYING       at most once, before COMPLETED

PAUSED, COMPLETED, FAILED or CANCELLED is the last event
until the job is started again
```

Any of the last events can follow JOB_STARTED directly. A job that is cancelled
or paused while it waits in the queue has no JOB_STARTED. When a job pauses or
ends, its waiting progress event is thrown away, so no progress follows the end.

A resumed job sends RESUMED and starts again at JOB_QUEUED. Do not depend on the
order of these two.

The library version 1.0.0 does not send STALLED and SOURCE_CHANGED. A later
version can.

### One consumer

Each event is delivered exactly once. A thread that waits for job A and throws
away the rest also throws away the end of job B. Read in one place and pass the
events on from there.

### Waking the consumer

`hydra_event_wake()` makes every waiting `hydra_event_wait()` return
`HYDRA_ERR_AGAIN`. It is not remembered: with nobody waiting, it does nothing.

## 6. Compatibility testing

These checks run for every change, on Linux, macOS and Windows.

| Check | Command | What it proves |
|---|---|---|
| Header is current | `make header-check` | `hydra.h` matches the Rust code it is made from. |
| Layout, both sides | every build | The Rust compiler and *your* C compiler check the same table of sizes and offsets. |
| Layout is frozen | `make ffi-compat` | Every size, offset, value and symbol in `crates/hydra-ffi/abi/abi-1.manifest` is still true. Additions pass, moves fail. |
| Old header, new library | `make ffi-test` | A test program, built with each header that was ever published, runs with today's library. |
| C and C++ dialects | `make ffi-test` | The header compiles as C99, C11 and C17, and as C++11 to C++17. |

If a static assertion in `hydra.h` fails in your build, your compiler lays out a
struct in a different way. Do not remove the assertion. Please report it.
