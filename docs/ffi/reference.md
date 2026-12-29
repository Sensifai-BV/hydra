# Reference

Every function, struct, constant and default in `hydra.h`, for version 1.0.0 of
the library and ABI version 1. [Using the engine](usage.md) explains how the
parts work together.

## Rules for every function

These are true unless the entry says something else.

- A function that returns `hydra_error_code_t` gives `HYDRA_OK` when it worked.
  Read the detail of a failure with `hydra_last_error` on the same thread.
- It is safe to call from any thread, and it does not block.
- A NULL engine, document or `out` pointer gives `HYDRA_ERR_INVALID_ARGUMENT`.
- An unknown `job_id` gives `HYDRA_ERR_NOT_FOUND`.
- After `hydra_engine_shutdown`, calls that create or start work or change engine
  limits give `HYDRA_ERR_SHUTDOWN`. Calls that read still work.
- When a call fails, `out` is not written.
- Strings and arrays you pass in are copied during the call.
- A panic inside the library gives `HYDRA_ERR_INTERNAL`. It never reaches your
  code.

## Version and errors

### hydra_ffi_abi_version

```c
uint32_t hydra_ffi_abi_version(void);
```

Returns the ABI version of the library. Compare it with `HYDRA_FFI_ABI_VERSION`
at the start of your program, and stop if they differ.

### hydra_ffi_version_string

```c
const char *hydra_ffi_version_string(void);
```

Returns the version of the library, such as `"1.0.0"`. Do not free it.

### hydra_error_name

```c
const char *hydra_error_name(uint32_t code);
```

Returns the name of a code, such as `"HYDRA_ERR_TIMEOUT"`. For an unknown code it
returns `"HYDRA_ERR_UNKNOWN"`, never NULL. Do not free it.

### hydra_last_error

```c
hydra_error_code_t hydra_last_error(hydra_error_t *out);
```

Gives the detail of the last failed call on this thread, and clears it. Every
other hydra call on the thread except the free functions clears it too, so read
it first.

Returns `HYDRA_OK` when `out` has a failure. Returns `HYDRA_ERR_NOT_FOUND` when
there is none, and then `out->code` is `HYDRA_OK`. Free the result with
`hydra_error_free`. It is safe to do that in both cases.

This is only for calls that failed. For a job that failed, read the event and the
snapshot.

### hydra_error_free

```c
void hydra_error_free(hydra_error_t *e);
```

Frees the message in the struct. NULL is allowed. The struct itself is yours.

### hydra_string_free

```c
void hydra_string_free(hydra_string_t value);
```

Frees one `hydra_string_t`. No function in this version returns a string by
itself, so you do not need it for snapshots, errors or arrays. Use their own free
functions.

### hydra_succeeded, hydra_failed, hydra_is_error

```c
static inline int hydra_succeeded(int code);
static inline int hydra_failed(int code);
static inline int hydra_is_error(int code);
```

Small helpers in the header. They are not symbols in the library, so a binding
must write its own. The macros `HYDRA_SUCCEEDED(code)`, `HYDRA_FAILED(code)` and
`HYDRA_IS_ERROR(code)` call them.

| Code | `hydra_succeeded` | `hydra_failed` | `hydra_is_error` |
|---|---|---|---|
| `HYDRA_OK` | 1 | 0 | 0 |
| `HYDRA_ERR_AGAIN` | 0 | 1 | 0 |
| any other | 0 | 1 | 1 |

## Configuration

### hydra_engine_config_init

```c
hydra_error_code_t hydra_engine_config_init(hydra_engine_config_t *config,
                                            uint32_t struct_size);
```

Fills the struct with [the defaults](#hydra_engine_config_t). In C and C++ use the
macro `HYDRA_ENGINE_CONFIG_INIT(&config)`, which passes the size for you. From
another language, pass the size of your own struct.

A size below 8 or above 4096 gives `HYDRA_ERR_INVALID_ARGUMENT`.

### hydra_job_config_init

```c
hydra_error_code_t hydra_job_config_init(hydra_job_config_t *config,
                                         uint32_t struct_size);
```

The same for a job, with [these defaults](#hydra_job_config_t). In C and C++ use
`HYDRA_JOB_CONFIG_INIT(&job)`.

### hydra_runtime_policy_init

```c
hydra_error_code_t hydra_runtime_policy_init(hydra_runtime_policy_t *policy);
```

Fills the policy with [the defaults](#hydra_runtime_policy_t): any network and
full power.

## Engine

### hydra_engine_create

```c
hydra_engine_t *hydra_engine_create(const hydra_engine_config_t *config);
```

Makes an engine and starts its threads. Returns NULL on failure, with the reason in
`hydra_last_error`. It takes some milliseconds. It does not read the state file:
call `hydra_engine_restore` for that.

Free it with `hydra_engine_destroy`.

### hydra_engine_shutdown

```c
hydra_error_code_t hydra_engine_shutdown(hydra_engine_t *engine,
                                         uint32_t timeout_ms);
```

Pauses the active jobs, saves the state if there is a `state_path`, sends
`HYDRA_EVENT_ENGINE_SHUTDOWN` and closes the event queue. **Blocks** for up to
about `timeout_ms`.

Returns `HYDRA_OK` when every transfer has stopped, and `HYDRA_ERR_TIMEOUT` when
one was still stopping. In both cases the engine is shut down and starts nothing
new. A second call returns `HYDRA_OK`. The engine cannot be started again.

### hydra_engine_destroy

```c
void hydra_engine_destroy(hydra_engine_t *engine);
```

Frees the engine. NULL is allowed. **Blocks** for up to about half a second, and up
to 2 seconds more if you did not call `hydra_engine_shutdown` first.

No other thread may be inside a call on this engine, and nobody may use the
handle afterwards.

### hydra_engine_set_policy

```c
hydra_error_code_t hydra_engine_set_policy(hydra_engine_t *engine,
                                           const hydra_runtime_policy_t *policy);
```

Replaces the runtime policy. It applies to jobs that start after the call. An
unknown `network_policy` or `power_mode` gives `HYDRA_ERR_INVALID_ARGUMENT`.

### hydra_engine_get_policy

```c
hydra_error_code_t hydra_engine_get_policy(hydra_engine_t *engine,
                                           hydra_runtime_policy_t *out);
```

Copies the current policy to `out`.

### hydra_engine_set_max_bytes_per_second

```c
hydra_error_code_t hydra_engine_set_max_bytes_per_second(hydra_engine_t *engine,
                                                         uint64_t bytes_per_second);
```

Changes the speed limit for all jobs together. 0 means no limit. Running downloads
follow it at once.

### hydra_engine_set_max_jobs

```c
hydra_error_code_t hydra_engine_set_max_jobs(hydra_engine_t *engine,
                                             uint32_t max_jobs);
```

Changes how many jobs run at the same time. 0 gives `HYDRA_ERR_INVALID_ARGUMENT`.
A higher number starts waiting jobs at once. A lower number does not stop running
jobs.

### hydra_engine_get_metrics

```c
hydra_error_code_t hydra_engine_get_metrics(hydra_engine_t *engine,
                                            hydra_metrics_t *out);
```

Copies the [counters](#hydra_metrics_t) to `out`.

### hydra_engine_list_jobs

```c
hydra_error_code_t hydra_engine_list_jobs(hydra_engine_t *engine,
                                          hydra_job_id_array_t *out);
```

Gives the id of every job in the engine, in the order they were created. Free the
result with `hydra_job_id_array_free`.

### hydra_job_id_array_free

```c
void hydra_job_id_array_free(hydra_job_id_array_t *a);
```

Frees the array and clears the struct. NULL is allowed.

### hydra_engine_snapshot

```c
hydra_error_code_t hydra_engine_snapshot(hydra_engine_t *engine);
```

Writes all jobs to the state file now. **Blocks** while it writes. The write is
atomic: a crash leaves the old file or the new one, never half of one.

Returns `HYDRA_ERR_INVALID_STATE` when the engine has no `state_path`, or a file
error such as `HYDRA_ERR_PERMISSION`. The engine saves by itself only when a job
pauses, ends, is removed or gets a new path, and at shutdown.

### hydra_engine_restore

```c
hydra_error_code_t hydra_engine_restore(hydra_engine_t *engine,
                                        size_t *out_restored);
```

Loads the jobs from the state file. **Blocks** while it reads. `out_restored`
receives the number of jobs and can be NULL. Nothing starts.

A job that was active comes back as `HYDRA_JOB_PAUSED`. Other jobs keep their
state. A job whose id is already in the engine is skipped.

| Code | Reason |
|---|---|
| `HYDRA_ERR_NOT_FOUND` | There is no state file. Normal on the first run. |
| `HYDRA_ERR_INVALID_STATE` | The engine has no `state_path`. |
| `HYDRA_ERR_PROTOCOL` | The file is not a hydra state file. |
| `HYDRA_ERR_UNSUPPORTED` | A newer hydra wrote the file. |

### hydra_engine_set_log_callback

```c
hydra_error_code_t hydra_engine_set_log_callback(hydra_engine_t *engine,
                                                 hydra_log_callback callback,
                                                 void *user_data,
                                                 uint32_t max_level);
```

Installs a log callback for this engine, or removes it when `callback` is NULL.
`max_level` is a [log level](#hydra_log_level_t). A larger number than
`HYDRA_LOG_TRACE` gives `HYDRA_ERR_INVALID_ARGUMENT`.

Once the call that removes it returns, no callback is running and you can free
`user_data`. Do not call hydra from the callback. See
[callbacks](usage.md#callbacks).

## Jobs

### hydra_job_create

```c
hydra_error_code_t hydra_job_create(hydra_engine_t *engine,
                                    const hydra_job_config_t *config,
                                    hydra_job_id_t *out_job_id);
```

Makes a job from a [job config](#hydra_job_config_t) and writes its id. It starts
only when `auto_start` is set. Sends `HYDRA_EVENT_JOB_CREATED`.

| Code | Reason |
|---|---|
| `HYDRA_ERR_INVALID_URL` | A URL cannot be read or has another scheme. |
| `HYDRA_ERR_INVALID_ARGUMENT` | The config was not initialized, or has no URL, no path, a path that ends in `/`, or a bad header, proxy, checksum or priority. |

The network and the disk are not touched yet. A missing folder or a wrong host
shows up later as `HYDRA_EVENT_FAILED`.

### hydra_job_create_from_metalink

```c
hydra_error_code_t hydra_job_create_from_metalink(hydra_engine_t *engine,
                                                  hydra_metalink_t *document,
                                                  size_t file_index,
                                                  const hydra_job_config_t *config,
                                                  hydra_job_id_t *out_job_id);
```

Makes a job for one file of a Metalink document. `config` works as in
`hydra_job_create`, but `urls` and `url_count` are ignored. Your own `checksum`
wins over the one in the document. The document can be freed after the call.

Returns `HYDRA_ERR_INVALID_ARGUMENT` also when `file_index` is too large, when no
mirror can be used, or when the name in the document would leave the folder.

### hydra_job_start

```c
hydra_error_code_t hydra_job_start(hydra_engine_t *engine,
                                   hydra_job_id_t job_id);
```

Starts a job that is CREATED, PAUSED, FAILED or CANCELLED. Ranges that are already
in the file are kept, and the rest is downloaded. Returns when the job is in the
queue. An active or completed job gives `HYDRA_ERR_INVALID_STATE`.

### hydra_job_pause

```c
hydra_error_code_t hydra_job_pause(hydra_engine_t *engine,
                                   hydra_job_id_t job_id);
```

Asks an active job to stop and keep its data. Wait for `HYDRA_EVENT_PAUSED`. A job
that is not active gives `HYDRA_ERR_INVALID_STATE`.

If the job finishes at the same moment, you get its end event instead.

### hydra_job_resume

```c
hydra_error_code_t hydra_job_resume(hydra_engine_t *engine,
                                    hydra_job_id_t job_id);
```

The same as `hydra_job_start`, but only for a PAUSED job. It also sends
`HYDRA_EVENT_RESUMED`. Any other state gives `HYDRA_ERR_INVALID_STATE`.

### hydra_job_cancel

```c
hydra_error_code_t hydra_job_cancel(hydra_engine_t *engine,
                                    hydra_job_id_t job_id,
                                    uint32_t mode);
```

Stops a job. `mode` is a [cancel mode](#hydra_cancel_mode_t). An active job stops a
moment later, and `HYDRA_EVENT_CANCELLED` tells you when. A CREATED or PAUSED job
is cancelled before the call returns.

A completed, failed or cancelled job gives `HYDRA_ERR_INVALID_STATE`.

`HYDRA_CANCEL_REMOVE_PARTIAL` deletes the file at `output_path` if the job wrote to
it. A file that was there before and that the job has not written to is kept.

### hydra_job_remove

```c
hydra_error_code_t hydra_job_remove(hydra_engine_t *engine,
                                    hydra_job_id_t job_id);
```

Forgets a job, also in the state file. The downloaded file stays. An active job
gives `HYDRA_ERR_INVALID_STATE`: pause or cancel it first, and wait for the
event.

### hydra_job_set_credentials

```c
hydra_error_code_t hydra_job_set_credentials(hydra_engine_t *engine,
                                             hydra_job_id_t job_id,
                                             const char *username,
                                             const char *password);
```

Sets the user name and password for HTTP Basic or FTP. NULL for both removes them.
The next start uses them, so pause and resume a running job. Use it after
`hydra_engine_restore`, because passwords are not saved.

### hydra_job_set_output_path

```c
hydra_error_code_t hydra_job_set_output_path(hydra_engine_t *engine,
                                             hydra_job_id_t job_id,
                                             const char *path);
```

Changes where the file is written. An active job gives `HYDRA_ERR_INVALID_STATE`. It
does not move the file. To keep what you have, move the file yourself before you
start the job again. If the new path has no file, the download starts from zero.

### hydra_job_set_max_bytes_per_second

```c
hydra_error_code_t hydra_job_set_max_bytes_per_second(hydra_engine_t *engine,
                                                      hydra_job_id_t job_id,
                                                      uint64_t bytes_per_second);
```

Changes the speed limit of one job. 0 means no limit of its own. A running download
follows it at once. The new value is not saved in the state file.

### hydra_job_get_state

```c
hydra_error_code_t hydra_job_get_state(hydra_engine_t *engine,
                                       hydra_job_id_t job_id,
                                       hydra_job_state_t *out_state);
```

Gives the [state](#hydra_job_state_t) of a job.

### hydra_job_get_progress

```c
hydra_error_code_t hydra_job_get_progress(hydra_engine_t *engine,
                                          hydra_job_id_t job_id,
                                          hydra_progress_t *out);
```

Copies the [progress](#hydra_progress_t) of a job. Nothing to free.

### hydra_job_get_snapshot

```c
hydra_error_code_t hydra_job_get_snapshot(hydra_engine_t *engine,
                                          hydra_job_id_t job_id,
                                          hydra_job_snapshot_t *out);
```

Copies everything about a job, with its own strings, so you can hand it to another
thread. Free it with `hydra_job_snapshot_free`.

### hydra_job_snapshot_free

```c
void hydra_job_snapshot_free(hydra_job_snapshot_t *s);
```

Frees the strings in the snapshot and clears them. NULL is allowed.

### hydra_job_get_sources

```c
hydra_error_code_t hydra_job_get_sources(hydra_engine_t *engine,
                                         hydra_job_id_t job_id,
                                         hydra_source_array_t *out);
```

**Experimental.** Lists the mirrors that the job uses. The list is empty until the
transfer starts, and for a server without range support. Free it with
`hydra_source_array_free`.

### hydra_source_array_free

```c
void hydra_source_array_free(hydra_source_array_t *a);
```

Frees the array with its strings and clears the struct. NULL is allowed.

## Events

### hydra_event_next

```c
hydra_error_code_t hydra_event_next(hydra_engine_t *engine,
                                    hydra_event_t *out);
```

Takes the next event. Returns `HYDRA_ERR_AGAIN` when there is none, and
`HYDRA_ERR_SHUTDOWN` when the engine has stopped and the queue is empty.

### hydra_event_wait

```c
hydra_error_code_t hydra_event_wait(hydra_engine_t *engine,
                                    uint32_t timeout_ms,
                                    hydra_event_t *out);
```

The same, but **blocks** for up to `timeout_ms`. 0 does not wait, and
`HYDRA_WAIT_FOREVER` has no limit. Returns `HYDRA_ERR_AGAIN` when the time is up or
when `hydra_event_wake` was called.

### hydra_event_wake

```c
hydra_error_code_t hydra_event_wake(hydra_engine_t *engine);
```

Makes every thread that waits in `hydra_event_wait` return `HYDRA_ERR_AGAIN`. If no
thread is waiting, nothing happens and the wake is not remembered. So set your own
flag first, and check it each time the wait returns.

### hydra_event_set_callback

```c
hydra_error_code_t hydra_event_set_callback(hydra_engine_t *engine,
                                            hydra_event_callback callback,
                                            void *user_data);
```

**Experimental.** Calls `callback` for each event, in addition to the queue. NULL
removes it. The queue still fills up, and old events are dropped if nobody reads
them. See [callbacks](usage.md#callbacks).

## Metalink

A Metalink document lists the mirrors, size and checksums of one or more files.
[The recipe](recipes.md#use-a-metalink) shows the usual order of calls.

### hydra_metalink_parse

```c
hydra_error_code_t hydra_metalink_parse(const char *xml,
                                        hydra_metalink_t **out_document);
```

Reads a document from text in memory. A document that cannot be read, or is larger
than 4 MiB, gives `HYDRA_ERR_INVALID_ARGUMENT`. Free the result with
`hydra_metalink_free`.

### hydra_metalink_open

```c
hydra_error_code_t hydra_metalink_open(const char *path,
                                       hydra_metalink_t **out_document);
```

The same for a local file. **Blocks** while it reads. It can also give a file error
such as `HYDRA_ERR_NOT_FOUND`.

### hydra_metalink_fetch

```c
hydra_error_code_t hydra_metalink_fetch(hydra_engine_t *engine,
                                        const char *url,
                                        hydra_metalink_t **out_document);
```

The same for an `http://` or `https://` URL. **Blocks** until the document is here.
It follows up to 10 redirects. It uses the user agent of the engine, but no proxy
and no login. It can also give `HYDRA_ERR_NETWORK` or `HYDRA_ERR_INVALID_URL`.

### hydra_metalink_free

```c
void hydra_metalink_free(hydra_metalink_t *document);
```

Frees the document. NULL is allowed.

### hydra_metalink_version

```c
hydra_metalink_version_t hydra_metalink_version(hydra_metalink_t *document);
```

Gives the [version](#hydra_metalink_version_t) of the format.
`HYDRA_METALINK_UNKNOWN` for a bad handle.

### hydra_metalink_files

```c
hydra_error_code_t hydra_metalink_files(hydra_metalink_t *document,
                                        hydra_metalink_file_array_t *out);
```

Lists the files in the document. Free the result with
`hydra_metalink_file_array_free`.

### hydra_metalink_file_array_free

```c
void hydra_metalink_file_array_free(hydra_metalink_file_array_t *a);
```

Frees the array with its strings and clears the struct. NULL is allowed.

### hydra_metalink_find_file

```c
hydra_error_code_t hydra_metalink_find_file(hydra_metalink_t *document,
                                            const char *name,
                                            size_t *out_index);
```

Finds a file by its full name or by the last part of its name. The index is for
`hydra_metalink_mirrors` and `hydra_job_create_from_metalink`. Returns
`HYDRA_ERR_NOT_FOUND` when no file has that name.

### hydra_metalink_mirrors

```c
hydra_error_code_t hydra_metalink_mirrors(hydra_metalink_t *document,
                                          size_t file_index,
                                          hydra_metalink_url_array_t *out);
```

Lists the mirrors of one file, best first. Mirrors that hydra cannot use, such as
`rsync://`, are left out. `HYDRA_ERR_NOT_FOUND` when `file_index` is too large.
Free the result with `hydra_metalink_url_array_free`.

### hydra_metalink_url_array_free

```c
void hydra_metalink_url_array_free(hydra_metalink_url_array_t *a);
```

Frees the array with its strings and clears the struct. NULL is allowed.

## Structs you fill in

### hydra_engine_config_t

Start with `HYDRA_ENGINE_CONFIG_INIT`. In the number fields up to
`event_queue_capacity`, 0 also means the default. Values above the maximum are
lowered to it.

| Field | Type | Default | Meaning |
|---|---|---|---|
| `size` | `uint32_t` | set | Set by the init call. |
| `version` | `uint32_t` | set | Set by the init call. |
| `max_jobs` | `uint32_t` | 4 | Jobs that run at the same time. At most 4096. |
| `max_connections` | `uint32_t` | 8 | Most connections for one job. At most 64. |
| `max_retries` | `uint32_t` | 3 | Tries after the first one. At most 64. |
| `progress_interval_ms` | `uint32_t` | 250 | Time between two progress events of a job. At least 10. |
| `event_queue_capacity` | `uint32_t` | 1024 | Events that can wait in the queue, 8 to 1048576. Progress does not count. |
| `worker_threads` | `uint32_t` | 0 | Threads of the engine. 0 means one for each CPU core. At most 1024. |
| `max_bytes_per_second` | `uint64_t` | 0 | Speed limit for all jobs together. 0 means none. |
| `adaptive_concurrency` | `uint8_t` | 1 | No effect on a job made with `HYDRA_JOB_CONFIG_INIT`. Use `adaptive` in the job config. |
| `range_stealing` | `uint8_t` | 1 | 1 lets a fast connection take over part of a slow connection's range. |
| `allow_insecure_tls` | `uint8_t` | 0 | 1 turns off the certificate check. Only for tests. |
| `reserved0` | `uint8_t` | 0 | Leave at 0. |
| `network_policy` | `uint32_t` | `HYDRA_NETWORK_ANY` | A [network policy](#hydra_network_policy_t). |
| `power_mode` | `uint32_t` | `HYDRA_POWER_NORMAL` | A [power mode](#hydra_power_mode_t). |
| `state_path` | `const char *` | NULL | File for saved jobs. NULL means nothing is saved. Missing folders are created. |
| `user_agent` | `const char *` | NULL | HTTP `User-Agent`. NULL means `hydra/` and the version of the engine. |
| `reserved[32]` | `uint8_t` | 0 | Leave at 0. |

### hydra_job_config_t

Start with `HYDRA_JOB_CONFIG_INIT`. You must set `urls`, `url_count` and
`output_path`.

| Field | Type | Default | Meaning |
|---|---|---|---|
| `size` | `uint32_t` | set | Set by the init call. |
| `version` | `uint32_t` | set | Set by the init call. |
| `urls` | `const char *const *` | NULL | URLs of the same file. `http`, `https` or `ftp`. |
| `url_count` | `size_t` | 0 | Number of URLs, 1 to 256. |
| `output_path` | `const char *` | NULL | File to write. The folder must exist. A file that exists is overwritten. |
| `headers` | `const hydra_header_t *` | NULL | Extra request headers. |
| `header_count` | `size_t` | 0 | Number of headers, at most 512. |
| `username` | `const char *` | NULL | Login name. Wins over a login in the URL. |
| `password` | `const char *` | NULL | Login password. |
| `proxy` | `const hydra_proxy_config_t *` | NULL | Proxy for this job, or NULL for none. |
| `checksum` | `hydra_checksum_t` | none | Expected digest. No check by default. |
| `max_connections` | `uint32_t` | 0 | 0 means the engine's number. It cannot go above that number. |
| `max_retries` | `uint32_t` | 0 | 0 means the engine's number. At most 64. |
| `priority` | `uint32_t` | `HYDRA_PRIORITY_NORMAL` | A [priority](#hydra_priority_t) in the queue. |
| `reserved0` | `uint32_t` | 0 | Leave at 0. |
| `max_bytes_per_second` | `uint64_t` | 0 | Speed limit of this job. 0 means none. |
| `resume` | `uint8_t` | 1 | 1 continues from the ranges that the engine recorded. 0 always starts from zero. |
| `adaptive` | `uint8_t` | 1 | 1 starts with one connection and adds more while they help. 0 opens all at once. |
| `auto_start` | `uint8_t` | 0 | 1 starts the job when it is created. |
| `reserved1` | `uint8_t` | 0 | Leave at 0. |
| `reserved[32]` | `uint8_t` | 0 | Leave at 0. |

### hydra_header_t

One request header.

| Field | Type | Meaning |
|---|---|---|
| `name` | `const char *` | Name without the colon. No spaces. |
| `value` | `const char *` | Value. No line breaks. |

### hydra_proxy_config_t

Set the whole struct to zero, then fill in the fields.

| Field | Type | Meaning |
|---|---|---|
| `kind` | `uint32_t` | A [proxy type](#hydra_proxy_type_t). |
| `port` | `uint16_t` | Port. Not 0. |
| `reserved[2]` | `uint8_t` | Leave at 0. |
| `host` | `const char *` | Host name or IP address. |
| `username` | `const char *` | Login name, or NULL. |
| `password` | `const char *` | Password, or NULL. |

### hydra_checksum_t

The expected digest, as bytes.

| Field | Type | Meaning |
|---|---|---|
| `algorithm` | `uint32_t` | A [checksum algorithm](#hydra_checksum_algorithm_t). |
| `reserved` | `uint32_t` | Leave at 0. |
| `digest` | `const uint8_t *` | The bytes of the digest, not hex text. |
| `digest_len` | `size_t` | Number of bytes. Must be the length of the algorithm. |

### hydra_runtime_policy_t

What the device allows now. Start with `hydra_runtime_policy_init`.

| Field | Type | Default | Meaning |
|---|---|---|---|
| `network_policy` | `uint32_t` | `HYDRA_NETWORK_ANY` | A [network policy](#hydra_network_policy_t). |
| `power_mode` | `uint32_t` | `HYDRA_POWER_NORMAL` | A [power mode](#hydra_power_mode_t). |
| `allow_cellular` | `uint8_t` | 1 | Stored, but no effect in version 1.0.0. |
| `allow_metered` | `uint8_t` | 1 | 0 together with `HYDRA_NETWORK_UNMETERED` makes new jobs fail. |
| `pause_on_low_battery` | `uint8_t` | 0 | Stored, but no effect in version 1.0.0. |
| `pause_when_backgrounded` | `uint8_t` | 0 | Stored, but no effect in version 1.0.0. |
| `reserved[4]` | `uint8_t` | 0 | Leave at 0. |

## Structs hydra fills in

### hydra_event_t

A plain copy. Nothing to free.

| Field | Type | Meaning |
|---|---|---|
| `kind` | `hydra_event_type_t` | The [event type](#hydra_event_type_t). |
| `state` | `hydra_job_state_t` | The [state](#hydra_job_state_t) of the job when the event was made. |
| `job_id` | `hydra_job_id_t` | The job, or 0 for `HYDRA_EVENT_ENGINE_SHUTDOWN`. |
| `progress` | `hydra_progress_t` | The [progress](#hydra_progress_t) at that time. In every event. |
| `error` | `hydra_error_code_t` | The code, in FAILED and RETRYING. Otherwise `HYDRA_OK`. |
| `http_status` | `int32_t` | HTTP status of the failure, or 0. |
| `os_error` | `int32_t` | System error (`errno` or `GetLastError`), or 0. |
| `reserved` | `uint32_t` | Ignore it. |
| `timestamp_ms` | `uint64_t` | Milliseconds since 1970. |
| `dropped_events` | `uint64_t` | Events dropped since the engine started. |

### hydra_progress_t

A plain copy. Nothing to free.

| Field | Type | Meaning |
|---|---|---|
| `bytes_downloaded` | `uint64_t` | Bytes in the file, with those from earlier runs. |
| `total_bytes` | `uint64_t` | Size of the file, or 0 when unknown. |
| `bytes_per_second` | `uint64_t` | Current speed, smoothed. |
| `average_bytes_per_second` | `uint64_t` | Average speed since the last start. |
| `eta_seconds` | `uint64_t` | Seconds left, or 0 when unknown. |
| `active_connections` | `uint32_t` | Connections in use. |
| `active_sources` | `uint32_t` | Mirrors in use. |
| `completed_ranges` | `uint32_t` | Separate finished parts of the file. It goes down when parts join. |
| `total_ranges` | `uint32_t` | Finished parts plus those in progress. |
| `retry_count` | `uint64_t` | Extra range requests. |
| `stall_count` | `uint64_t` | Ranges taken back from a connection that failed or stopped. |

### hydra_job_snapshot_t

Free it with `hydra_job_snapshot_free`.

| Field | Type | Meaning |
|---|---|---|
| `id` | `hydra_job_id_t` | The job. |
| `state` | `hydra_job_state_t` | The [state](#hydra_job_state_t). |
| `error_code` | `hydra_error_code_t` | Why the job failed, or `HYDRA_OK`. |
| `progress` | `hydra_progress_t` | The [progress](#hydra_progress_t). |
| `url` | `hydra_string_t` | The URL in use, after redirects. The first URL before that. |
| `output_path` | `hydra_string_t` | The file. |
| `file_name` | `hydra_string_t` | Name from the server or the URL. Empty before RESOLVED. |
| `error_message` | `hydra_string_t` | Why the job failed, as text. Empty when it did not. |
| `created_at_ms` | `uint64_t` | Milliseconds since 1970. |
| `started_at_ms` | `uint64_t` | Last start, or 0. |
| `finished_at_ms` | `uint64_t` | When it completed, failed or was cancelled, or 0. |

### hydra_error_t

Free it with `hydra_error_free`.

| Field | Type | Meaning |
|---|---|---|
| `code` | `hydra_error_code_t` | The [error code](#hydra_error_code_t). |
| `os_error` | `int32_t` | System error, or 0. |
| `http_status` | `int32_t` | HTTP status, or 0. |
| `message` | `hydra_string_t` | Text for people. |

### hydra_metrics_t

Counters since the engine was created. Nothing to free.

| Field | Type | Meaning |
|---|---|---|
| `bytes_received` | `uint64_t` | Bytes from the network. |
| `bytes_written` | `uint64_t` | Bytes written to files. |
| `request_count` | `uint64_t` | Range requests of finished transfers. |
| `retry_count` | `uint64_t` | Job retries. |
| `error_count` | `uint64_t` | Failed tries. |
| `stall_count` | `uint64_t` | Ranges taken back from a connection that failed or stopped. |
| `jobs_created` | `uint64_t` | Jobs created, without restored ones. |
| `jobs_completed` | `uint64_t` | Jobs completed. |
| `jobs_failed` | `uint64_t` | Jobs failed. |
| `events_dropped` | `uint64_t` | Events dropped because the queue was full. |

### hydra_string_t

Text owned by hydra.

| Field | Type | Meaning |
|---|---|---|
| `data` | `char *` | UTF-8 with a zero byte at the end. NULL when there is no value. |
| `len` | `size_t` | Length in bytes without the zero byte. |

### hydra_job_id_array_t

From `hydra_engine_list_jobs`.

| Field | Type | Meaning |
|---|---|---|
| `items` | `hydra_job_id_t *` | The ids, or NULL when empty. |
| `len` | `size_t` | Number of ids. |

### hydra_source_info_t

**Experimental.** One mirror of a job.

| Field | Type | Meaning |
|---|---|---|
| `id` | `hydra_source_id_t` | Position in the list, from 0. |
| `url` | `hydra_string_t` | URL of the mirror. |
| `bytes_downloaded` | `uint64_t` | Bytes from this mirror in this run. |
| `bytes_per_second` | `uint64_t` | Current speed. |
| `latency_us` | `uint64_t` | Always 0 in version 1.0.0. |
| `active_connections` | `uint32_t` | Connections to this mirror. |
| `error_count` | `uint32_t` | Always 0 in version 1.0.0. |
| `active` | `uint8_t` | 1 when it has a connection. |
| `reserved[7]` | `uint8_t` | Ignore it. |

### hydra_source_array_t

**Experimental.** From `hydra_job_get_sources`.

| Field | Type | Meaning |
|---|---|---|
| `items` | `hydra_source_info_t *` | The mirrors, or NULL when empty. |
| `len` | `size_t` | Number of mirrors. |

### hydra_metalink_file_t

One file in a Metalink document.

| Field | Type | Meaning |
|---|---|---|
| `name` | `hydra_string_t` | Relative name. NULL when the name is not safe to use. |
| `digest` | `hydra_string_t` | Strongest digest, as `algorithm:hex`, or NULL. |
| `version` | `hydra_string_t` | Version text, or NULL. |
| `size` | `uint64_t` | Size in bytes, or 0 when not given. |
| `piece_length` | `uint64_t` | Bytes in one piece, or 0. |
| `piece_count` | `size_t` | Number of piece digests. |
| `mirror_count` | `size_t` | All mirrors in the document. |
| `fetchable_count` | `size_t` | Mirrors that hydra can use. |
| `max_connections` | `uint32_t` | Connection limit for each mirror, or 0. |
| `pieces_tile` | `uint8_t` | 1 when the pieces match the size. Otherwise they are not used. |
| `signed_` | `uint8_t` | 1 when the document has a signature. Hydra does not check it. |
| `name_usable` | `uint8_t` | 1 when `name` can be used. |
| `reserved[5]` | `uint8_t` | Ignore it. |

### hydra_metalink_file_array_t

From `hydra_metalink_files`.

| Field | Type | Meaning |
|---|---|---|
| `items` | `hydra_metalink_file_t *` | The files, or NULL when empty. |
| `len` | `size_t` | Number of files. |

### hydra_metalink_url_t

One mirror in a Metalink document.

| Field | Type | Meaning |
|---|---|---|
| `url` | `hydra_string_t` | URL. |
| `location` | `hydra_string_t` | Country code in lowercase, or NULL. |
| `protocol` | `hydra_string_t` | `http`, `https` or `ftp`. |
| `priority` | `uint32_t` | 1 is the best. |
| `max_connections` | `uint32_t` | Connection limit of this mirror, or 0. |
| `fetchable` | `uint8_t` | Always 1, because other mirrors are left out. |
| `reserved[7]` | `uint8_t` | Ignore it. |

### hydra_metalink_url_array_t

From `hydra_metalink_mirrors`.

| Field | Type | Meaning |
|---|---|---|
| `items` | `hydra_metalink_url_t *` | The mirrors, or NULL when empty. |
| `len` | `size_t` | Number of mirrors. |

## Handles, ids and callback types

| Name | What it is |
|---|---|
| `hydra_engine_t` | The engine. You only hold a pointer to it. |
| `hydra_metalink_t` | A Metalink document. You only hold a pointer to it. It does not change, so many threads can read it. |
| `hydra_job_id_t` | `uint64_t`. Never 0. It stays the same after a restore. |
| `hydra_source_id_t` | `uint64_t`. |
| `hydra_event_callback` | `void (*)(const hydra_event_t *event, void *user_data)` |
| `hydra_log_callback` | `void (*)(uint32_t level, const char *message, void *user_data)` |

## Enums

Every value is a `uint32_t`. In C11 and C17 the type name is `uint32_t` itself. In
C++ and C23 it is a real enum with that size.

### hydra_error_code_t

[Every code](usage.md#every-code) has the causes, and says if a retry helps.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_OK` | 0 | Success. |
| `HYDRA_ERR_INVALID_ARGUMENT` | 1 | A bad argument. |
| `HYDRA_ERR_INVALID_URL` | 2 | A URL that cannot be used. |
| `HYDRA_ERR_INVALID_STATE` | 3 | Wrong state for this call. |
| `HYDRA_ERR_UNSUPPORTED` | 4 | Not supported. |
| `HYDRA_ERR_AGAIN` | 5 | No event now. Not a failure. |
| `HYDRA_ERR_NETWORK` | 6 | HTTP error from the server. |
| `HYDRA_ERR_CONNECTION` | 7 | Connection refused or lost. |
| `HYDRA_ERR_TIMEOUT` | 8 | Time ran out. |
| `HYDRA_ERR_PROTOCOL` | 9 | Wrong answer, or TLS failure. |
| `HYDRA_ERR_IO` | 10 | File error. |
| `HYDRA_ERR_PERMISSION` | 11 | No permission for the file. |
| `HYDRA_ERR_NO_SPACE` | 12 | Disk full. |
| `HYDRA_ERR_CHECKSUM` | 13 | Digest does not match. |
| `HYDRA_ERR_VERIFICATION` | 14 | The file could not be checked. |
| `HYDRA_ERR_CANCELLED` | 15 | Stopped by you. |
| `HYDRA_ERR_NOT_FOUND` | 16 | Job, file or folder not found. |
| `HYDRA_ERR_ALREADY_EXISTS` | 17 | File exists. |
| `HYDRA_ERR_RESOURCE_LIMIT` | 18 | The policy does not allow it. |
| `HYDRA_ERR_SHUTDOWN` | 19 | The engine was shut down. |
| `HYDRA_ERR_INTERNAL` | 20 | A bug in hydra. |

### hydra_job_state_t

[Job life cycle](usage.md#job-life-cycle) has the details.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_JOB_CREATED` | 0 | Not started. |
| `HYDRA_JOB_QUEUED` | 1 | Waits for a slot. |
| `HYDRA_JOB_RESOLVING` | 2 | Asks the sources. |
| `HYDRA_JOB_DOWNLOADING` | 3 | Moves bytes. |
| `HYDRA_JOB_PAUSED` | 4 | Stopped, can continue. |
| `HYDRA_JOB_VERIFYING` | 5 | Checks the digest. |
| `HYDRA_JOB_COMPLETED` | 6 | Done. |
| `HYDRA_JOB_FAILED` | 7 | Stopped by an error. |
| `HYDRA_JOB_CANCELLED` | 8 | Stopped by you. |

### hydra_event_type_t

[Events](usage.md#events) has the order and what to read.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_EVENT_JOB_CREATED` | 0 | Job made. |
| `HYDRA_EVENT_JOB_QUEUED` | 1 | Waits for a slot. |
| `HYDRA_EVENT_JOB_STARTED` | 2 | Got a slot. |
| `HYDRA_EVENT_RESOLVED` | 3 | Size is known. |
| `HYDRA_EVENT_PROGRESS` | 4 | Progress. |
| `HYDRA_EVENT_PAUSED` | 5 | Paused. |
| `HYDRA_EVENT_RESUMED` | 6 | Resume accepted. |
| `HYDRA_EVENT_RETRYING` | 7 | A try failed, another follows. |
| `HYDRA_EVENT_SOURCE_CHANGED` | 8 | Not sent in version 1.0.0. |
| `HYDRA_EVENT_STALLED` | 9 | Not sent in version 1.0.0. |
| `HYDRA_EVENT_VERIFYING` | 10 | Hashing starts. |
| `HYDRA_EVENT_COMPLETED` | 11 | Done. |
| `HYDRA_EVENT_FAILED` | 12 | Failed. |
| `HYDRA_EVENT_CANCELLED` | 13 | Cancelled. |
| `HYDRA_EVENT_ENGINE_SHUTDOWN` | 14 | Engine stopped. |

### hydra_cancel_mode_t

For `hydra_job_cancel`.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_CANCEL_KEEP_PARTIAL` | 0 | Keep the file, so that a later start can continue. |
| `HYDRA_CANCEL_REMOVE_PARTIAL` | 1 | Delete the file. |

### hydra_priority_t

For `priority` in the job config.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_PRIORITY_LOW` | 0 | Goes last. |
| `HYDRA_PRIORITY_NORMAL` | 1 | Default. |
| `HYDRA_PRIORITY_HIGH` | 2 | Goes first. |

### hydra_checksum_algorithm_t

For `algorithm` in `hydra_checksum_t`.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_CHECKSUM_NONE` | 0 | No check. |
| `HYDRA_CHECKSUM_MD5` | 1 | 16 bytes. |
| `HYDRA_CHECKSUM_SHA1` | 2 | 20 bytes. |
| `HYDRA_CHECKSUM_SHA256` | 3 | 32 bytes. |
| `HYDRA_CHECKSUM_SHA512` | 4 | 64 bytes. |
| `HYDRA_CHECKSUM_BLAKE3` | 5 | 32 bytes. |

### hydra_proxy_type_t

For `kind` in `hydra_proxy_config_t`.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_PROXY_NONE` | 0 | No proxy. |
| `HYDRA_PROXY_HTTP` | 1 | HTTP proxy. An `ftp://` job fails with `HYDRA_ERR_UNSUPPORTED`. |
| `HYDRA_PROXY_SOCKS4` | 2 | SOCKS4. The URL must have an IPv4 address, not a host name. |
| `HYDRA_PROXY_SOCKS4A` | 3 | SOCKS4a. The proxy looks up the host name. |
| `HYDRA_PROXY_SOCKS5` | 4 | SOCKS5. The proxy looks up the host name. |

### hydra_network_policy_t

For `network_policy`.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_NETWORK_ANY` | 0 | Any network. |
| `HYDRA_NETWORK_UNMETERED` | 1 | Jobs fail with `HYDRA_ERR_RESOURCE_LIMIT` while `allow_metered` is 0. |
| `HYDRA_NETWORK_WIFI_ONLY` | 2 | No effect in version 1.0.0. |

### hydra_power_mode_t

For `power_mode`.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_POWER_NORMAL` | 0 | Full speed. |
| `HYDRA_POWER_BATTERY_SAVER` | 1 | Half the connections. Progress at most once a second. |
| `HYDRA_POWER_RESTRICTED` | 2 | One connection. Progress at most every 2 seconds. |

### hydra_log_level_t

For the log callback.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_LOG_ERROR` | 0 | Errors. |
| `HYDRA_LOG_WARN` | 1 | Warnings. |
| `HYDRA_LOG_INFO` | 2 | Normal messages. |
| `HYDRA_LOG_DEBUG` | 3 | Details. |
| `HYDRA_LOG_TRACE` | 4 | Everything. |

### hydra_metalink_version_t

From `hydra_metalink_version`.

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_METALINK_UNKNOWN` | 0 | Not known. |
| `HYDRA_METALINK_V3` | 3 | Metalink 3.0. |
| `HYDRA_METALINK_V4` | 4 | Metalink 4, RFC 5854. |

## Constants and macros

| Name | Value | Meaning |
|---|---|---|
| `HYDRA_FFI_ABI_VERSION` | 1 | ABI version of the header. |
| `HYDRA_FFI_VERSION` | `"1.0.0"` | Library version that the header belongs to. |
| `HYDRA_FFI_VERSION_MAJOR`, `HYDRA_FFI_VERSION_MINOR`, `HYDRA_FFI_VERSION_PATCH` | 1, 0, 0 | The same as numbers. |
| `HYDRA_FFI_VERSION_NUMBER` | 1000000 | major × 1000000 + minor × 1000 + patch, for `#if`. |
| `HYDRA_ENGINE_CONFIG_VERSION`, `HYDRA_JOB_CONFIG_VERSION` | 1 | `version` of the config structs. |
| `HYDRA_WAIT_FOREVER` | `UINT32_MAX` | No time limit in `hydra_event_wait`. |
| `HYDRA_ENGINE_CONFIG_INIT(c)`, `HYDRA_JOB_CONFIG_INIT(c)` | | Call the init function with the right size. |
| `HYDRA_SUCCEEDED(code)`, `HYDRA_FAILED(code)`, `HYDRA_IS_ERROR(code)` | | [Test a code](#hydra_succeeded-hydra_failed-hydra_is_error). |
| `HYDRA_USE_SHARED` | | Define it before the include when you link to `hydra.dll`. |
