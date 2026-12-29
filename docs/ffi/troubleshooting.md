# Troubleshooting

Find your problem in the headings. To see what the engine does, turn on the
[log](recipes.md#logging) first.

## Building and linking

**Undefined symbols such as `iconv`, `dlopen` or `BCryptGenRandom`.** The static
library needs system libraries. Add those in `native-static-libs.txt`, after
`libhydra.a` on the command line.

**`image not found` or `Library not loaded` on macOS.** The program looks for the
shared library under the path where it was built. Set its name as in
[macOS](macos.md#shared-library), or link the static library.

**`libhydra.so: cannot open shared object file` on Linux.** Set `LD_LIBRARY_PATH`
or an rpath. See [Linux](linux.md#shared-library).

**`pkg-config --static` still gives a program that needs `libhydra.so`.** The linker
takes the shared library when both are in the folder. Give the path of `libhydra.a`
yourself, as in [Linux](linux.md#linking).

**`unresolved external symbol __imp_hydra_...` on Windows.** `HYDRA_USE_SHARED` is
defined, but you link the static library. Remove one of the two. See
[Windows](windows.md).

**`mismatch detected for 'RuntimeLibrary'` on Windows.** Your program uses `/MD` and
the library uses `/MT`. See
[the C runtime](windows.md#the-c-runtime).

**A static assertion fails in `hydra.h`.** The header does not fit your compiler or
the file was changed. Take `hydra.h` from the same archive as the library.

## The engine or the job is not created

**`HYDRA_ERR_INVALID_ARGUMENT` with a message about `size` or `version`.** The config
was not initialized. Call `HYDRA_ENGINE_CONFIG_INIT` or `HYDRA_JOB_CONFIG_INIT`
first, and do not clear the struct after it.

**`hydra_last_error` gives `HYDRA_ERR_NOT_FOUND`.** The last call on this thread did
not fail, or you read the error already, or the failure was on another thread. For a
job that failed, look at the event and the snapshot.

## A job does nothing

**No event except JOB_CREATED.** The job is not started. Call `hydra_job_start` or
set `auto_start`.

**The job stays in QUEUED.** `max_jobs` other jobs are running.

**The job stays in RESOLVING.** The server accepted the connection and does not
answer. There is no timeout setting. See
[set a time limit](recipes.md#set-a-time-limit).

**Events are missing.** Another thread reads the queue too, or the reader stopped at
the end of another job. Read in one place.

**The loop never ends after a shutdown.** It does not handle `HYDRA_ERR_SHUTDOWN`.
See [waiting](usage.md#waiting).

## A job fails

**`HYDRA_ERR_NOT_FOUND`, HTTP status 0.** The folder of `output_path` does not exist.
Hydra does not create it. For a missing file on the server you get
`HYDRA_ERR_NETWORK` with HTTP status 404.

**`HYDRA_ERR_IO`, `os_error` 0, and a message about looking up the address.** The host
name does not resolve. The engine does not retry this one, so start the job again
when the network is back.

**`HYDRA_ERR_PROTOCOL` and a message about a certificate.** The server uses a
certificate that the built-in Mozilla list does not trust. Certificates that you
added to the system are not used.

**`HYDRA_ERR_NETWORK` with 401 or 403.** The login is missing or wrong. After a
restore, set the password again. Some servers also refuse an unknown user agent: set
`user_agent`.

**`HYDRA_ERR_CHECKSUM` again and again.** The wrong file is still there and is only
hashed again. Delete it, then start the job.

**`HYDRA_ERR_RESOURCE_LIMIT`.** The runtime policy says `HYDRA_NETWORK_UNMETERED` and
`allow_metered` is 0.

**It takes some seconds to fail with 404.** The engine retries every HTTP error. Set
`max_retries` to 1 to make it shorter.

## A job starts again from zero

- The server has no range support. The log says `no range support or unknown size`.
- The file on the server changed.
- You moved or deleted the local file.
- It is a new job. Only a restored job, or the same job in the same engine,
  continues.
- The program ended without a save. Call `hydra_engine_snapshot` during the
  download. See [saving and restoring](usage.md#saving-and-restoring).

## It is slow, or uses one connection

- The engine starts with one connection and adds more only while they help. A small
  file, a speed limit or a server limit keeps it at one.
- `ftp://`, and servers without range support, always use one connection.
- With mirrors, only those with the same strong `ETag` are used. See
  [mirrors](recipes.md#download-from-mirrors).
- `HYDRA_POWER_BATTERY_SAVER` and `HYDRA_POWER_RESTRICTED` lower the number.

## It crashes

- `free()` was used on memory from hydra. Use the matching `hydra_*_free`.
- `hydra_engine_destroy` ran while another thread was inside a hydra call. End your
  event thread first. See [shutting down](usage.md#shutting-down).
- In a garbage-collected language, the callback or its data was collected. Keep a
  reference, or use the queue.

## Report a bug

Open an [issue](https://github.com/Sensifai-BV/hydra/issues) with the result of
`hydra_ffi_version_string()`, your platform, the error name and message, and the log
at `HYDRA_LOG_TRACE`. Remove private URLs first, because the log can contain them.
