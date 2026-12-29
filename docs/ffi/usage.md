# Using the engine

This page explains how the parts of libhydra work together. It starts with a
complete client, then covers each part. For one function or field, use the
[reference](reference.md).

There are three things to know:

- An **engine** owns the threads, the connections and the limits. Make one and
  keep it for the life of the program.
- A **job** is one file to download. It is a number (`hydra_job_id_t`), not a
  pointer, so you can store it.
- An **event** tells you what happened to a job. You read events from a queue.

File data never passes through your program. The engine writes it to
`output_path` itself.

## A complete client

This client shows progress on one thread and takes commands on another: `p`
pauses, `r` resumes, `c` cancels and `q` quits. Ctrl-C also quits. If you quit
and run the same command again, the download continues.

It uses POSIX threads. On Windows, change `pthread_create` and `poll` to the
Windows calls. The hydra calls are the same.

```c
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include "hydra.h"

typedef struct {
    hydra_engine_t *engine;
    hydra_job_id_t job;
    atomic_int done;       /* set when the job can do no more */
    int result;            /* exit code, read after the thread ends */
} client_t;

static volatile sig_atomic_t interrupted;

static void on_sigint(int sig)
{
    (void)sig;
    interrupted = 1;
}

static void print_error(const char *what)
{
    hydra_error_t e;
    hydra_last_error(&e);
    fprintf(stderr, "%s: %s: %s\n", what, hydra_error_name(e.code),
            e.message.data ? e.message.data : "no detail");
    hydra_error_free(&e);
}

/* The one place that reads events. It ends when the engine shuts down. */
static void *read_events(void *arg)
{
    client_t *c = arg;
    uint64_t saved_at = 0;
    hydra_event_t ev;

    for (;;) {
        hydra_error_code_t rc = hydra_event_wait(c->engine, HYDRA_WAIT_FOREVER, &ev);
        if (rc == HYDRA_ERR_AGAIN) {
            continue;
        }
        if (rc != HYDRA_OK) {
            return NULL;                       /* HYDRA_ERR_SHUTDOWN */
        }
        if (ev.job_id != c->job) {
            continue;
        }
        switch (ev.kind) {
        case HYDRA_EVENT_PROGRESS:
            printf("%llu / %llu bytes, %llu bytes/s\n",
                   (unsigned long long)ev.progress.bytes_downloaded,
                   (unsigned long long)ev.progress.total_bytes,
                   (unsigned long long)ev.progress.bytes_per_second);
            /* Save every 5 seconds, so a crash loses little. */
            if (ev.timestamp_ms - saved_at > 5000) {
                saved_at = ev.timestamp_ms;
                hydra_engine_snapshot(c->engine);
            }
            break;
        case HYDRA_EVENT_RETRYING:
            printf("retrying after %s\n", hydra_error_name(ev.error));
            break;
        case HYDRA_EVENT_PAUSED:
            printf("paused\n");
            break;
        case HYDRA_EVENT_COMPLETED:
            printf("completed\n");
            c->result = 0;
            c->done = 1;
            break;
        case HYDRA_EVENT_FAILED: {
            /* The event has the code. The snapshot has the message. */
            hydra_job_snapshot_t s;
            if (hydra_job_get_snapshot(c->engine, c->job, &s) == HYDRA_OK) {
                printf("failed: %s: %s\n", hydra_error_name(s.error_code),
                       s.error_message.data);
                hydra_job_snapshot_free(&s);
            }
            c->done = 1;
            break;
        }
        case HYDRA_EVENT_CANCELLED:
            printf("cancelled\n");
            c->done = 1;
            break;
        default:
            break;                             /* other kinds need no action */
        }
    }
}

/* Find an unfinished job for this file from an earlier run, or return 0. */
static hydra_job_id_t find_job(hydra_engine_t *engine, const char *path)
{
    hydra_job_id_t found = 0;
    hydra_job_id_array_t ids;
    if (hydra_engine_list_jobs(engine, &ids) != HYDRA_OK) {
        return 0;
    }
    for (size_t i = 0; i < ids.len && !found; i++) {
        hydra_job_snapshot_t s;
        if (hydra_job_get_snapshot(engine, ids.items[i], &s) != HYDRA_OK) {
            continue;
        }
        if (s.state != HYDRA_JOB_COMPLETED && strcmp(s.output_path.data, path) == 0) {
            found = s.id;
        }
        hydra_job_snapshot_free(&s);
    }
    hydra_job_id_array_free(&ids);
    return found;
}

int main(int argc, char **argv)
{
    if (argc != 3) {
        fprintf(stderr, "usage: %s <url> <file>\n", argv[0]);
        return 2;
    }
    if (hydra_ffi_abi_version() != HYDRA_FFI_ABI_VERSION) {
        fprintf(stderr, "hydra.h and libhydra do not match\n");
        return 1;
    }

    client_t c = { .result = 1 };
    hydra_engine_config_t config;
    HYDRA_ENGINE_CONFIG_INIT(&config);
    config.state_path = "client-state.json";
    c.engine = hydra_engine_create(&config);
    if (!c.engine) {
        print_error("engine");
        return 1;
    }

    /* NOT_FOUND only means there is no state file yet. */
    hydra_error_code_t rc = hydra_engine_restore(c.engine, NULL);
    if (rc != HYDRA_OK && rc != HYDRA_ERR_NOT_FOUND) {
        print_error("restore");
    }

    c.job = find_job(c.engine, argv[2]);
    if (!c.job) {
        const char *urls[] = { argv[1] };
        hydra_job_config_t job;
        HYDRA_JOB_CONFIG_INIT(&job);
        job.urls = urls;
        job.url_count = 1;
        job.output_path = argv[2];
        if (hydra_job_create(c.engine, &job, &c.job) != HYDRA_OK) {
            print_error("job");
            hydra_engine_destroy(c.engine);
            return 1;
        }
    }

    signal(SIGINT, on_sigint);
    pthread_t reader;
    if (pthread_create(&reader, NULL, read_events, &c) != 0) {
        hydra_engine_destroy(c.engine);
        return 1;
    }

    /* start also continues a paused, failed or cancelled job. */
    if (hydra_job_start(c.engine, c.job) != HYDRA_OK) {
        print_error("start");
        c.done = 1;
    }

    while (!c.done && !interrupted) {
        struct pollfd in = { .fd = STDIN_FILENO, .events = POLLIN };
        char key;
        if (poll(&in, 1, 200) <= 0) {
            continue;
        }
        if (read(STDIN_FILENO, &key, 1) != 1 || key == 'q') {
            break;
        }
        rc = HYDRA_OK;
        if (key == 'p') {
            rc = hydra_job_pause(c.engine, c.job);
        } else if (key == 'r') {
            rc = hydra_job_resume(c.engine, c.job);
        } else if (key == 'c') {
            rc = hydra_job_cancel(c.engine, c.job, HYDRA_CANCEL_REMOVE_PARTIAL);
        }
        if (rc != HYDRA_OK) {
            print_error("command");            /* for example, pause twice */
        }
    }

    /* Pause what runs, save the state, and end the reader thread. */
    if (hydra_engine_shutdown(c.engine, 5000) != HYDRA_OK) {
        print_error("shutdown");
    }
    pthread_join(reader, NULL);
    hydra_engine_destroy(c.engine);
    return c.result;
}
```

Build it like [the first program](README.md#build-and-run-it). On Linux, add
`-pthread`.

## Job life cycle

A job is always in one state. Read it with `hydra_job_get_state`, or from the
`state` field of an event or a snapshot.

```text
                  start            slot free          size known
      CREATED ----------> QUEUED ----------> RESOLVING ----------> DOWNLOADING
                            ^                                          |
                resume or   |                                          | checksum set
                   start    |                                          v
                            +------ PAUSED                         VERIFYING
                            +------ FAILED                             |
                            +------ CANCELLED                          v
                                                                   COMPLETED
```

| State | Meaning |
|---|---|
| `HYDRA_JOB_CREATED` | Made, not started. |
| `HYDRA_JOB_QUEUED` | Started, and waiting for one of the `max_jobs` slots. |
| `HYDRA_JOB_RESOLVING` | Asking each source for the size and for range support. |
| `HYDRA_JOB_DOWNLOADING` | Moving bytes. A retry in the middle of a transfer stays in this state. |
| `HYDRA_JOB_VERIFYING` | Hashing the file. Only with a checksum. |
| `HYDRA_JOB_PAUSED` | Stopped. The file and the record of finished ranges are kept. |
| `HYDRA_JOB_COMPLETED` | Done. The only state a job cannot leave. |
| `HYDRA_JOB_FAILED` | Stopped by an error. You can start it again. |
| `HYDRA_JOB_CANCELLED` | Stopped by you. You can start it again. |

The four active states are QUEUED, RESOLVING, DOWNLOADING and VERIFYING. A job
in the wrong state for a call gives `HYDRA_ERR_INVALID_STATE`:

| Call | Allowed in |
|---|---|
| `hydra_job_start` | CREATED, PAUSED, FAILED, CANCELLED |
| `hydra_job_resume` | PAUSED |
| `hydra_job_pause` | the four active states |
| `hydra_job_cancel` | CREATED, PAUSED and the four active states |
| `hydra_job_remove` | every state except the four active ones |
| `hydra_job_set_output_path` | every state except the four active ones |
| `hydra_job_set_credentials`, `hydra_job_set_max_bytes_per_second` | every state |

`hydra_job_start`, `hydra_job_pause` and a `hydra_job_cancel` of an active job
return at once. They only make the request. The event tells you when it
happened.

**What start continues from.** The engine keeps a record of the byte ranges it
has written. Start and resume fetch only what is missing. The job begins again
from zero when any of these is true:

- the job has `resume = 0`;
- it was cancelled with `HYDRA_CANCEL_REMOVE_PARTIAL`;
- the server has no range support, or does not say the size;
- the size or the strong `ETag` on the server changed;
- the local file is missing, or shorter than the record says.

A new job never continues an old file. If a file already exists at
`output_path`, a new job writes over it without asking.

## Events

Read events with `hydra_event_wait`, which blocks, or `hydra_event_next`, which
does not. The event is copied into your struct, so there is nothing to free.

| Event | When | What to read |
|---|---|---|
| `HYDRA_EVENT_JOB_CREATED` | `hydra_job_create` made the job. | `job_id` |
| `HYDRA_EVENT_JOB_QUEUED` | The job was started and waits for a slot. | |
| `HYDRA_EVENT_JOB_STARTED` | The job got its slot. | |
| `HYDRA_EVENT_RESOLVED` | The size and range support are known. Comes again on each retry that gets this far. | `progress.total_bytes`, and the snapshot for `file_name` and `url` |
| `HYDRA_EVENT_PROGRESS` | At most every `progress_interval_ms`. | `progress` |
| `HYDRA_EVENT_RETRYING` | A try failed and another will follow. | `error`, `http_status`, `os_error` |
| `HYDRA_EVENT_VERIFYING` | All bytes are here and hashing starts. | |
| `HYDRA_EVENT_PAUSED` | The job stopped after a pause or a shutdown. | `progress` |
| `HYDRA_EVENT_RESUMED` | `hydra_job_resume` was accepted. Not sent for `hydra_job_start`. | |
| `HYDRA_EVENT_COMPLETED` | The file is complete, and verified if you gave a checksum. | `progress` |
| `HYDRA_EVENT_FAILED` | The job stopped with an error. | `error`, `http_status`, `os_error` |
| `HYDRA_EVENT_CANCELLED` | The job was cancelled. | |
| `HYDRA_EVENT_ENGINE_SHUTDOWN` | The last event of the engine. `job_id` is 0. | |
| `HYDRA_EVENT_SOURCE_CHANGED`, `HYDRA_EVENT_STALLED` | Defined, but version 1.0.0 does not send them. | |

### Order

For one job the order is:

```text
JOB_CREATED
JOB_QUEUED -> JOB_STARTED -> RESOLVED -> PROGRESS (many) -> VERIFYING -> end
```

- The end is one of PAUSED, COMPLETED, FAILED or CANCELLED. After it, the job
  sends nothing until you start it again. No old PROGRESS arrives late.
- Any step can be missing. A bad host fails before RESOLVED. A small file can
  complete with no PROGRESS.
- RETRYING goes back to a new RESOLVED, or to the end.
- RESUMED comes close to the JOB_QUEUED of the same resume. Do not depend on
  which of the two is first.
- Two jobs have no order between them.

### What can be lost

The queue has a limit, `event_queue_capacity`. A slow reader does not lose the
result of a job:

- PROGRESS: only the newest one of each job waits in the queue.
- COMPLETED, FAILED, CANCELLED and ENGINE_SHUTDOWN are never dropped.
- When the queue is full, the oldest of the other events is dropped.
  `dropped_events` in the next event counts them.

So use COMPLETED, FAILED and CANCELLED for your logic, and read the state when
you need to be sure of anything else.

### Waiting

| Return code | Meaning | Do this |
|---|---|---|
| `HYDRA_OK` | `out` has an event. | Handle it. |
| `HYDRA_ERR_AGAIN` | Time ran out, or `hydra_event_wake` was called. | Check your own flags and wait again. |
| `HYDRA_ERR_SHUTDOWN` | The engine stopped and the queue is empty. | End the loop. |

Do not write `while (hydra_event_wait(...) != HYDRA_OK) continue;`. After a
shutdown it never ends.

## Errors

Almost every call returns a `hydra_error_code_t`. There are two places to read
the detail, because there are two kinds of failure:

- **The call failed.** Call `hydra_last_error` on the same thread, before any
  other hydra call. It gives the message, the system error and the HTTP status.
  Reading it also clears it, so read it once.
- **The job failed later.** The call was fine and the event has `error`,
  `http_status` and `os_error`. The message is in the job snapshot, in
  `error_message`.

```c
static void report(hydra_engine_t *engine, const hydra_event_t *ev)
{
    hydra_job_snapshot_t s;
    if (hydra_job_get_snapshot(engine, ev->job_id, &s) != HYDRA_OK) {
        return;
    }
    fprintf(stderr, "job %llu: %s, HTTP %d, system error %d: %s\n",
            (unsigned long long)ev->job_id, hydra_error_name(ev->error),
            (int)ev->http_status, (int)ev->os_error, s.error_message.data);
    hydra_job_snapshot_free(&s);
}
```

Use the code in your logic and show the message to people. The text of a
message can change.

### Every code

"Engine retries" says if the engine tries again by itself, up to `max_retries`
times. "Start again" says if it makes sense for you to call `hydra_job_start`
after the job failed.

| Code | Cause | Engine retries | Start again |
|---|---|---|---|
| `HYDRA_OK` | Success. | | |
| `HYDRA_ERR_INVALID_ARGUMENT` | NULL where a value is needed, text that is not UTF-8, a config that was not initialized, a value out of range, or a bad header, proxy or digest. | no | no, fix the call |
| `HYDRA_ERR_INVALID_URL` | The URL cannot be read, or is not `http`, `https` or `ftp`. Also a redirect to such a URL. | no | no |
| `HYDRA_ERR_INVALID_STATE` | The job is in the wrong state for this call. Or the engine has no `state_path`, and you called snapshot or restore. | | |
| `HYDRA_ERR_UNSUPPORTED` | The state file is from a newer hydra. | | |
| `HYDRA_ERR_AGAIN` | No event now. Not a failure. | | |
| `HYDRA_ERR_NETWORK` | The server answered with an HTTP error. `http_status` has the number. | yes, for every status, 404 too | for 5xx and 429, later |
| `HYDRA_ERR_CONNECTION` | Connection refused, reset or closed. | yes | yes, later |
| `HYDRA_ERR_TIMEOUT` | The network timed out. From `hydra_engine_shutdown`: a transfer was still stopping. | yes | yes |
| `HYDRA_ERR_PROTOCOL` | A wrong or cut answer, a TLS failure such as a bad certificate, or more than 10 redirects. From restore: the state file is damaged. | yes | sometimes |
| `HYDRA_ERR_IO` | A file error with no code of its own. **A host name that does not resolve also gives this code**, with `os_error` 0. | no | yes, if it was the host name |
| `HYDRA_ERR_PERMISSION` | You may not write the file. | no | after you fix it |
| `HYDRA_ERR_NO_SPACE` | The disk is full. On Windows a full disk gives `HYDRA_ERR_IO` with `os_error` 112. | no | after you free space |
| `HYDRA_ERR_CHECKSUM` | The bytes do not match the digest. | no | only after you delete the file, see below |
| `HYDRA_ERR_VERIFICATION` | The file could not be read for hashing. Or no mirror has the size that the Metalink states. | no | sometimes |
| `HYDRA_ERR_CANCELLED` | The work was stopped. You see the CANCELLED event, not this code. | | |
| `HYDRA_ERR_NOT_FOUND` | No job with that id. From restore: no state file yet. As a job error: the folder of `output_path` does not exist. From `hydra_last_error`: nothing failed. | no | after you make the folder |
| `HYDRA_ERR_ALREADY_EXISTS` | The system said that a file exists. Rare. | no | |
| `HYDRA_ERR_RESOURCE_LIMIT` | The runtime policy does not allow the network now. | no | after you change the policy |
| `HYDRA_ERR_SHUTDOWN` | The engine was shut down. | | make a new engine |
| `HYDRA_ERR_INTERNAL` | A bug in hydra. Please report it with the message. | no | |

After `HYDRA_ERR_CHECKSUM` the full, wrong file stays on disk and the engine
still counts its bytes as present. Another start only hashes the same file
again. Delete the file, then start the job, and it downloads everything again.

### Retries

One try covers the whole job: ask the sources, transfer, finish. The engine
makes one try plus `max_retries` more. It waits up to 0.5 s before the second
try, and doubles the limit each time to at most 30 s. Finished ranges are kept
between tries.

`max_retries = 0` means "use the default", which is 3. You cannot turn retries
off; the smallest number is 1.

## Progress numbers

| Field | Note |
|---|---|
| `bytes_downloaded` | Includes bytes from earlier runs of a resumed job. |
| `total_bytes` | 0 when the server does not say the size. Check before you divide. |
| `bytes_per_second` | Smoothed. Use it for display. |
| `average_bytes_per_second` | Only bytes from this start, divided by its time. |
| `eta_seconds` | 0 when unknown, and also at the end. |
| `active_connections` | Starts at 1 and grows only while more connections help. |

You do not need events to draw a progress bar. `hydra_job_get_progress` returns
the same struct at any time.

## Memory and strings

**You give, hydra copies.** Every string, array and struct you pass in is copied
before the call returns. This includes the `urls`, `headers`, `proxy` and
`digest` pointers in a config. Strings must be UTF-8 and end with a zero byte.

**hydra gives, hydra frees:**

| You got it from | Free it with |
|---|---|
| `hydra_engine_create` | `hydra_engine_destroy` |
| `hydra_last_error` | `hydra_error_free` |
| `hydra_job_get_snapshot` | `hydra_job_snapshot_free` |
| `hydra_engine_list_jobs` | `hydra_job_id_array_free` |
| `hydra_job_get_sources` | `hydra_source_array_free` |
| `hydra_metalink_parse`, `hydra_metalink_open`, `hydra_metalink_fetch` | `hydra_metalink_free` |
| `hydra_metalink_files` | `hydra_metalink_file_array_free` |
| `hydra_metalink_mirrors` | `hydra_metalink_url_array_free` |
| `hydra_error_name`, `hydra_ffi_version_string` | nothing, the text is static |
| events, progress, metrics, policy | nothing, they are plain copies |

- A free function releases the whole result, with the strings inside. Do not
  call `hydra_string_free` on a string that is a field of such a result.
- Every free function takes NULL, except `hydra_string_free`, which takes the
  struct by value and accepts an empty one.
- The struct free functions clear your struct, so a second call does nothing. A
  second free of an engine or a Metalink document is a bug.
- A `hydra_string_t` is valid until you free the result. `data` can be NULL when
  there is no value. An empty text in a snapshot is `""`, not NULL.
- When a call fails, it does not write its result. Do not free it.

## Threads and callbacks

You can call every function from any thread, and from several threads at once.
There are three limits:

- `hydra_engine_destroy` must be the last call. No other thread may be inside a
  hydra call on that engine.
- Read events on one thread. More threads are safe, but each event goes to only
  one of them.
- `hydra_last_error` belongs to the thread that made the failing call.

These calls can block: `hydra_event_wait`, `hydra_engine_shutdown`,
`hydra_engine_destroy`, `hydra_engine_snapshot`, `hydra_engine_restore`,
`hydra_metalink_open` and `hydra_metalink_fetch`. Do not call them on a UI
thread. With a `state_path`, `hydra_job_remove`, `hydra_job_set_output_path` and
a cancel of an inactive job also write the state file.

Hydra installs no signal handlers. Do not call hydra from a signal handler. Set
a flag there and act on it in your loop.

### Callbacks

There are two callbacks, and both are optional. The event callback gets the same
events as the queue, in addition to the queue. It is marked experimental. The
log callback gets [log lines](recipes.md#logging).

In both callbacks:

- The callback can run on an engine thread, or on your own thread inside the
  call that caused it. For example, `hydra_job_create` calls it with
  JOB_CREATED before it returns. Do not hold a lock during a hydra call if the
  callback takes the same lock.
- Return fast. A slow callback slows down the download.
- The pointer you receive is valid only during the callback. Copy what you need.
- Do not call hydra from the callback.
- `user_data` must live until the callback is cleared. For the log callback, no
  call is running once you have cleared it. For the event callback, one last
  call can still be running at that moment.

## Saving and restoring

Set `state_path` and the engine keeps its jobs in that file. The file has the
URLs, the path, the settings and the record of finished ranges. The data itself
is in the output file.

The engine writes the state file by itself only when a job pauses, ends, is
removed or gets a new path, and at shutdown. It does **not** write it while a
job runs. If your program can crash or be killed, call
`hydra_engine_snapshot` after you create a job and every few seconds during a
download, as the client above does.

`hydra_engine_restore` loads the file into a new engine. Call it once, before
you create jobs:

- `HYDRA_ERR_NOT_FOUND` on the first run is normal.
- Nothing starts by itself. A job that was active comes back as PAUSED. Other
  jobs keep their state, so a failed job is still FAILED. Use `hydra_job_start`,
  which works for all of them.
- Job ids stay the same.
- If you create a job before the restore, it can get the id of a saved job, and
  that saved job is then skipped. The next save also replaces the old file.
- Use one state file for one engine. Two engines overwrite each other's file.

Some things are not saved, and you must set them again:

| Not saved | What you can do |
|---|---|
| The password. The user name is saved. | `hydra_job_set_credentials` |
| A rate limit you set with `hydra_job_set_max_bytes_per_second` | Set it again. The limit from the job config is saved. |
| The proxy password | Nothing. Create the job again. |
| `Authorization`, `Proxy-Authorization` and `Cookie` headers | Nothing. Create the job again. |

A new job starts from zero, so for logins prefer `username` and `password` over
an `Authorization` header when a restart must be able to continue.

URLs are saved in full, with the query part. If your links have a token in
them, protect the state file like a password.

## Shutting down

1. `hydra_engine_shutdown(engine, timeout_ms)` pauses the active jobs, saves the
   state and closes the queue. No new network work starts after it returns.
   `HYDRA_ERR_TIMEOUT` means that a transfer needed longer to stop. The state is
   saved in that case too.
2. The event reader gets the last events, then `HYDRA_ERR_SHUTDOWN`. Wait for
   that thread to end.
3. `hydra_engine_destroy(engine)` frees everything.

After a shutdown you can still read states, snapshots and metrics until you
destroy the engine. Calls that start work return `HYDRA_ERR_SHUTDOWN`.

If you skip step 1, destroy does it for you with a limit of 2 seconds. That is
correct for a small program with one thread.
