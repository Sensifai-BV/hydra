# libhydra on Android

Android decides when your app runs. Hydra downloads only while it runs. The engine
cannot keep your process alive. So run it in a service, save the state in time, and
continue later.

Hydra also does not ask Android about the network or the battery. Your app does
that, and tells the engine.

## The archive

```text
libhydra-<version>-android/
    include/hydra.h
    jniLibs/<abi>/libhydra.so      arm64-v8a, armeabi-v7a, x86_64, x86
    static/<abi>/libhydra.a        for your own native library
    cmake/hydra-config.cmake
```

It is built for API level 21 (Android 5.0) and later.

## Add it to a project

The library exports C functions, not JNI functions. Kotlin cannot call it directly.
Write a small C library that links hydra and has the `Java_...` functions you want.

The CMake package picks the right library for each ABI:

```cmake
# app/src/main/cpp/CMakeLists.txt
cmake_minimum_required(VERSION 3.22)
project(hydra_jni C)

list(APPEND CMAKE_PREFIX_PATH "${CMAKE_SOURCE_DIR}/../../../../third_party/libhydra/cmake")
find_package(hydra REQUIRED)

add_library(hydra_jni SHARED hydra_jni.c)
target_link_libraries(hydra_jni PRIVATE hydra::hydra log)
```

```kotlin
android {
    externalNativeBuild {
        cmake { path = file("src/main/cpp/CMakeLists.txt") }
    }
}
```

Then load it with `System.loadLibrary("hydra_jni")`.

If you load `libhydra.so` in another way, such as from Flutter, copy the `jniLibs`
folder to `app/src/main/`, or point Gradle at it:

```kotlin
android {
    sourceSets["main"].jniLibs.srcDir("$rootDir/third_party/libhydra/jniLibs")
}
```

## Events as a Flow

One thread reads the queue. It ends when the engine shuts down:

```kotlin
class HydraEngine(statePath: String) {
    private val handle: Long = nativeCreate(statePath)
    private val sink = MutableSharedFlow<HydraEvent>(extraBufferCapacity = 256)
    val events: SharedFlow<HydraEvent> = sink

    // nativeEventWait calls hydra_event_wait with HYDRA_WAIT_FOREVER, and again
    // after HYDRA_ERR_AGAIN. It returns null after HYDRA_ERR_SHUTDOWN.
    private val reader = thread(name = "hydra-events") {
        while (true) {
            val event = nativeEventWait(handle) ?: break
            runBlocking { sink.emit(event) }
        }
    }

    /** Blocks for up to 5 seconds. Do not call it on the main thread. */
    fun close() {
        nativeShutdown(handle, 5_000)
        reader.join()
        nativeDestroy(handle)
    }

    private external fun nativeCreate(statePath: String): Long
    private external fun nativeEventWait(handle: Long): HydraEvent?
    private external fun nativeShutdown(handle: Long, timeoutMs: Int)
    private external fun nativeDestroy(handle: Long)
}
```

`HydraEvent` is a class of your own. Do not use `hydra_event_set_callback`: it runs
on a thread that the JVM does not know.

## Background work

| Situation | Use |
|---|---|
| The user started a download and waits for it | A foreground service with a notification |
| A long download that must go on when the user leaves the app | A user-initiated data transfer job (API 34 and later) |
| Work that can wait for Wi-Fi or a charger | WorkManager |

The steps are always the same:

1. Create the engine with a `state_path` and call `hydra_engine_restore`.
2. Start the jobs you want.
3. Show the progress from the events.
4. When Android stops the work, for example in `onStopJob` or `onDestroy`, call
   `hydra_engine_shutdown`. It pauses the jobs and saves them.

Android can also end your process with no warning. Call `hydra_engine_snapshot`
every few seconds, or the last part of the download is lost.

## Where to save

`output_path` is a file path. The folders from `filesDir` and
`getExternalFilesDir()` work and need no permission:

```kotlin
val statePath = File(context.filesDir, "hydra-state.json").absolutePath
```

A `content://` URI does not work. Download to a private file, copy it with
`ContentResolver.openOutputStream()` after `HYDRA_EVENT_COMPLETED`, and delete the
private file.

## Battery and network

Set `power_mode` to `HYDRA_POWER_BATTERY_SAVER` when `PowerManager.isPowerSaveMode` is
true. For "only on Wi-Fi", watch `ConnectivityManager` and pause the jobs yourself.
`allow_cellular`, `pause_on_low_battery` and `pause_when_backgrounded` have no effect
in version 1.0.0. See
[the policy table](recipes.md#save-power-and-data-on-a-phone).

## Size

For a smaller library, build it with the `dist` profile:

```bash
scripts/package-ffi-android.sh --profile dist
```

Read [what it changes](other-platforms.md#the-dist-profile) first.
