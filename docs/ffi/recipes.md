# Recipes

Short answers for common tasks. Each one shows only the lines that matter. They
use these names from [the first program](README.md#your-first-download):
`engine`, `config` (engine config), `job` (job config) and `id`. Set engine
config fields after `HYDRA_ENGINE_CONFIG_INIT` and before
`hydra_engine_create`. Set job config fields after `HYDRA_JOB_CONFIG_INIT` and
before `hydra_job_create`.

The end of this page lists [what is not supported](#not-supported).

## Show progress

Use the progress in the event. `total_bytes` is 0 when the server does not say
the size.

```c
static void show(const hydra_progress_t *p)
{
    if (p->total_bytes) {
        double percent = 100.0 * (double)p->bytes_downloaded / (double)p->total_bytes;
        printf("\r%5.1f%%  %llu KiB/s  %llu s left   ", percent,
               (unsigned long long)(p->bytes_per_second / 1024),
               (unsigned long long)p->eta_seconds);
    } else {
        printf("\r%llu bytes   ", (unsigned long long)p->bytes_downloaded);
    }
    fflush(stdout);
}
```

Call it for each `HYDRA_EVENT_PROGRESS`. Or call `hydra_job_get_progress` from
your own timer:

```c
hydra_progress_t p;
if (hydra_job_get_progress(engine, id, &p) == HYDRA_OK) {
    show(&p);
}
```

Change how often the events come with `config.progress_interval_ms`. The default
is 250 and the smallest value is 10.

## Name the file from the server

You choose `output_path` before the download starts. The engine does not choose
a name for you. After `HYDRA_EVENT_RESOLVED` the snapshot has the name that the
server or the URL suggests. Rename the file when the job is done:

```c
static int rename_to_suggested(hydra_engine_t *engine, hydra_job_id_t id)
{
    int rc = -1;
    hydra_job_snapshot_t s;
    if (hydra_job_get_snapshot(engine, id, &s) != HYDRA_OK) {
        return -1;
    }
    if (s.file_name.len > 0) {
        rc = rename(s.output_path.data, s.file_name.data);
    }
    hydra_job_snapshot_free(&s);
    return rc;
}
```

`file_name` never has a folder part. `rename` can replace a file that exists,
so check first.

## Continue after a restart

Set `state_path`, restore, then start the jobs that are not complete:

```c
config.state_path = "downloads.json";
engine = hydra_engine_create(&config);

size_t restored = 0;
hydra_engine_restore(engine, &restored);   /* NOT_FOUND on the first run */

hydra_job_id_array_t ids;
if (hydra_engine_list_jobs(engine, &ids) == HYDRA_OK) {
    for (size_t i = 0; i < ids.len; i++) {
        hydra_job_state_t state;
        if (hydra_job_get_state(engine, ids.items[i], &state) == HYDRA_OK
            && state == HYDRA_JOB_PAUSED) {
            hydra_job_start(engine, ids.items[i]);
        }
    }
    hydra_job_id_array_free(&ids);
}
```

Save during the download too, or a crash loses the record:

```c
hydra_engine_snapshot(engine);
```

[Saving and restoring](usage.md#saving-and-restoring) explains what is saved and
what is not.

## Download from mirrors

Give several URLs of the same file, at most 256:

```c
const char *urls[] = {
    "https://mirror-a.example/big.iso",
    "https://mirror-b.example/big.iso",
};
job.urls = urls;
job.url_count = 2;
```

The connections are divided between the mirrors. With 8 connections and 2
mirrors, each gets 4.

The engine uses a second mirror only when it can prove that both have the same
file. The size and a strong `ETag` must be equal. Mirrors of different owners
often send different `ETag` values, and then only the first working URL is used.
No error is reported for this. A [Metalink](#use-a-metalink) solves it, because
it states the size.

A mirror that fails at the start is skipped, and the job continues with the
others.

To see what each mirror does:

```c
hydra_source_array_t sources;
if (hydra_job_get_sources(engine, id, &sources) == HYDRA_OK) {
    for (size_t i = 0; i < sources.len; i++) {
        printf("%s: %llu bytes, %u connections\n", sources.items[i].url.data,
               (unsigned long long)sources.items[i].bytes_downloaded,
               (unsigned)sources.items[i].active_connections);
    }
    hydra_source_array_free(&sources);
}
```

This call is experimental and can change.

## Use a Metalink

A Metalink file lists the mirrors, the size and the checksums of a file. The
engine reads version 3 (`.metalink`) and version 4 (`.meta4`), up to 4 MiB.

```c
hydra_metalink_t *doc = NULL;
hydra_error_code_t rc =
    hydra_metalink_fetch(engine, "https://example.com/big.iso.meta4", &doc);
if (rc == HYDRA_OK) {
    size_t index = 0;
    rc = hydra_metalink_find_file(doc, "big.iso", &index);
    if (rc == HYDRA_OK) {
        /* urls and url_count can stay empty: the document has them. */
        rc = hydra_job_create_from_metalink(engine, doc, index, &job, &id);
    }
    hydra_metalink_free(doc);          /* the job keeps its own copy */
}
```

Use `hydra_metalink_open` for a local file and `hydra_metalink_parse` for text in
memory. `hydra_metalink_files` lists the entries, and `hydra_metalink_mirrors`
the mirrors of one entry.

- If you do not set a checksum, the strongest one in the document is used.
- If the document has piece checksums, each piece is checked at the end, and a
  bad piece is downloaded again.
- `hydra_metalink_fetch` blocks. It does not use the proxy or the login of a job.
- A signature in the document is not checked.

## Verify a checksum

Give the digest as raw bytes, not as hex text:

```c
static const char hex[] =
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
static uint8_t digest[32];
for (size_t i = 0; i < sizeof digest; i++) {
    unsigned byte;
    if (sscanf(hex + 2 * i, "%2x", &byte) != 1) {
        break;                                  /* not a hex digit */
    }
    digest[i] = (uint8_t)byte;
}
job.checksum.algorithm = HYDRA_CHECKSUM_SHA256;
job.checksum.digest = digest;
job.checksum.digest_len = sizeof digest;
```

| Algorithm | Bytes |
|---|---|
| `HYDRA_CHECKSUM_MD5` | 16 |
| `HYDRA_CHECKSUM_SHA1` | 20 |
| `HYDRA_CHECKSUM_SHA256` | 32 |
| `HYDRA_CHECKSUM_SHA512` | 64 |
| `HYDRA_CHECKSUM_BLAKE3` | 32 |

The file is hashed after the last byte. A wrong file ends with
`HYDRA_EVENT_FAILED` and `HYDRA_ERR_CHECKSUM`. The file stays on disk, so
delete it. You must also delete it before you start the same job again.

## Send headers and cookies

```c
const hydra_header_t headers[] = {
    { "Referer", "https://example.com/downloads" },
    { "Cookie", "session=abc123" },
};
job.headers = headers;
job.header_count = 2;
```

At most 512 headers. The name has no colon, and a value cannot contain a line
break. Set the user agent for the whole engine with `config.user_agent`.

If the server redirects to another host, `Cookie` and `Authorization` are not
sent there. Other headers are.

`Cookie` and `Authorization` are not written to the state file. See
[what is not saved](usage.md#saving-and-restoring).

## Log in

```c
job.username = "alice";
job.password = "secret";
```

This is HTTP Basic login, or the login for `ftp://`. A URL such as
`https://alice:secret@example.com/file` works too. The engine takes the login
out of the URL, so it does not appear in snapshots or logs.

For a token, send the header yourself:

```c
const hydra_header_t auth[] = { { "Authorization", "Bearer abc123" } };
job.headers = auth;
job.header_count = 1;
```

A wrong login fails with `HYDRA_ERR_NETWORK` and HTTP status 401 or 403. Give a
new login and start again:

```c
hydra_job_set_credentials(engine, id, "alice", "new-secret");
hydra_job_start(engine, id);
```

## Use a proxy

```c
hydra_proxy_config_t proxy = {
    .kind = HYDRA_PROXY_SOCKS5,
    .host = "127.0.0.1",
    .port = 1080,
    .username = NULL,
    .password = NULL,
};
job.proxy = &proxy;
```

| Kind | Protocol |
|---|---|
| `HYDRA_PROXY_HTTP` | HTTP proxy. `https://` goes through a `CONNECT` tunnel. |
| `HYDRA_PROXY_SOCKS4` | SOCKS4. The URL must have an IPv4 address, not a host name. |
| `HYDRA_PROXY_SOCKS4A` | SOCKS4a. The proxy looks up the host name. |
| `HYDRA_PROXY_SOCKS5` | SOCKS5. The proxy looks up the host name. |

The proxy belongs to one job. There is no engine setting, and the `http_proxy`
environment variables are not read.

**An HTTP proxy does not work with `ftp://`.** Such a job fails with
`HYDRA_ERR_UNSUPPORTED` and never connects directly. Use a SOCKS proxy for FTP.

## Limit the speed

```c
config.max_bytes_per_second = 10 * 1024 * 1024;   /* all jobs together */
job.max_bytes_per_second = 2 * 1024 * 1024;       /* this job */
```

Both limits apply, and 0 means no limit. You can change them during a download,
and the change works at once:

```c
hydra_engine_set_max_bytes_per_second(engine, 0);
hydra_job_set_max_bytes_per_second(engine, id, 512 * 1024);
```

Speed limits do not apply to `ftp://`.

## Limit the connections

```c
config.max_connections = 8;   /* most for one job, 1 to 64 */
job.max_connections = 4;      /* this job; 0 means the engine's number */
```

A job cannot go above the engine's number. The number is a maximum. The engine
starts with one connection and adds more while they help, and it uses at most
one connection for each 256 KiB of file size.

To open all of them at the start, turn this off **for the job**. The engine
field with the same purpose has no effect on a job that you set up with
`HYDRA_JOB_CONFIG_INIT`:

```c
job.adaptive = 0;
```

## Run many downloads

Use one engine and one job for each file. `max_jobs` jobs run at the same time
and the others wait:

```c
config.max_jobs = 3;
```

```c
static size_t add_all(hydra_engine_t *engine, const char *const *urls,
                      const char *const *paths, size_t count)
{
    size_t added = 0;
    for (size_t i = 0; i < count; i++) {
        hydra_job_config_t job;
        hydra_job_id_t id;
        HYDRA_JOB_CONFIG_INIT(&job);
        job.urls = &urls[i];
        job.url_count = 1;
        job.output_path = paths[i];
        job.auto_start = 1;
        if (hydra_job_create(engine, &job, &id) == HYDRA_OK) {
            added++;
        }
    }
    return added;
}
```

Count the ends in your event loop:

```c
size_t left = add_all(engine, list, paths, count);
hydra_event_t ev;
while (left > 0 && hydra_event_wait(engine, HYDRA_WAIT_FOREVER, &ev) == HYDRA_OK) {
    if (ev.kind == HYDRA_EVENT_COMPLETED || ev.kind == HYDRA_EVENT_FAILED
        || ev.kind == HYDRA_EVENT_CANCELLED) {
        left--;
    }
}
```

- `job.priority` decides who goes first in the queue: `HYDRA_PRIORITY_HIGH`,
  `HYDRA_PRIORITY_NORMAL`, then `HYDRA_PRIORITY_LOW`. Jobs with the same
  priority go in the order you created them. A running job is never stopped for
  another one.
- `hydra_engine_set_max_jobs` changes the number later.
- The most sockets at once is `max_jobs` × `max_connections`.
- Finished jobs stay in the engine until you call `hydra_job_remove`. It does
  not delete the file.
- Give each job its own `output_path`. The engine does not check for two jobs
  with the same path.

## Cancel and clean up

```c
hydra_job_cancel(engine, id, HYDRA_CANCEL_REMOVE_PARTIAL);
```

`HYDRA_CANCEL_KEEP_PARTIAL` leaves the file, and `hydra_job_start` can continue
it later. Wait for `HYDRA_EVENT_CANCELLED` before you use the path for something
else.

`HYDRA_CANCEL_REMOVE_PARTIAL` deletes only a file that the job wrote to. If
`output_path` names a file that already exists, it stays until the server has
answered and the download begins. From then on it is replaced.

## Set a time limit

The engine has no timeout setting. A server that accepts the connection and then
says nothing can hold a job for a long time. Keep your own clock, and stop a job
that makes no progress:

```c
static int too_slow(hydra_engine_t *engine, hydra_job_id_t id,
                    uint64_t *last_bytes, unsigned *quiet_checks)
{
    hydra_progress_t p;
    if (hydra_job_get_progress(engine, id, &p) != HYDRA_OK) {
        return 0;
    }
    if (p.bytes_downloaded != *last_bytes) {
        *last_bytes = p.bytes_downloaded;
        *quiet_checks = 0;
        return 0;
    }
    return ++*quiet_checks >= 30;     /* call this once a second */
}
```

Then call `hydra_job_pause`. A later `hydra_job_resume` makes new connections.

## Logging

Hydra prints nothing. Install a log callback to see what it does:

```c
static void on_log(uint32_t level, const char *message, void *user_data)
{
    (void)user_data;
    fprintf(stderr, "[hydra %u] %s\n", (unsigned)level, message);
}
```

```c
hydra_engine_set_log_callback(engine, on_log, NULL, HYDRA_LOG_DEBUG);
```

The levels go from `HYDRA_LOG_ERROR` (0) to `HYDRA_LOG_TRACE` (4). You get the
level you ask for and everything more serious. Version 1.0.0 writes only WARN and
INFO lines. Remove the callback by passing NULL:

```c
hydra_engine_set_log_callback(engine, NULL, NULL, HYDRA_LOG_ERROR);
```

Follow the [callback rules](usage.md#callbacks). Do not build program logic on
log lines. Use events for that.

## Read the counters

```c
hydra_metrics_t m;
if (hydra_engine_get_metrics(engine, &m) == HYDRA_OK) {
    printf("%llu jobs done, %llu failed, %llu bytes\n",
           (unsigned long long)m.jobs_completed,
           (unsigned long long)m.jobs_failed,
           (unsigned long long)m.bytes_received);
}
```

They count from the start of the engine and are not saved.

## Save power and data on a phone

The engine cannot see the battery or the kind of network. Your program tells it:

```c
hydra_runtime_policy_t policy;
hydra_runtime_policy_init(&policy);
policy.power_mode = HYDRA_POWER_BATTERY_SAVER;
hydra_engine_set_policy(engine, &policy);
```

| Setting | Effect in version 1.0.0 |
|---|---|
| `HYDRA_POWER_BATTERY_SAVER` | Half the connections, and progress at most once a second. |
| `HYDRA_POWER_RESTRICTED` | One connection, and progress at most every 2 seconds. |
| `HYDRA_NETWORK_UNMETERED` with `allow_metered = 0` | A job that gets its slot fails with `HYDRA_ERR_RESOURCE_LIMIT`. |
| `HYDRA_NETWORK_WIFI_ONLY`, `allow_cellular`, `pause_on_low_battery`, `pause_when_backgrounded` | Stored, but **no effect**. |

The policy applies to jobs that start after the call. To stop the jobs that run
now, call `hydra_job_pause` for each one.

## Not supported

| You may look for | In version 1.0.0 |
|---|---|
| Data in memory or in a callback | No. The engine writes to a file path. |
| A file descriptor, a `content://` URI or a security-scoped URL | No, only a path. |
| Upload, POST or another method | No. |
| Login other than Basic (Digest, NTLM, OAuth, client certificates) | No. You can send your own `Authorization` header. |
| A cookie jar | No. Send a `Cookie` header. |
| Your own CA certificate, or the certificates of the system | No. The Mozilla list is built in. `allow_insecure_tls` turns the check off and is only for tests. |
| Proxy settings from the environment, or a proxy for all jobs | No. Set `job.proxy` on each job. |
| A timeout setting, or no retries at all | No. |
| `sftp://`, `file://`, torrents or streaming video | No. Only `http`, `https` and `ftp`. |
| Several connections, mirrors, HTTP proxy or a speed limit with `ftp://` | No. One connection to the first URL. |
| A list of URLs changed after the job is created | No. Create a new job. |
| Creating the folder for the file | No. Create it first. |
