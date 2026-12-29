# libhydra on iOS

iOS decides when your app runs. Hydra downloads only while it runs. When iOS
suspends the app, the engine stops with it. So save the state in time, and continue
when the app is back.

## The archive

```text
libhydra-<version>-apple.zip
    Hydra.xcframework/    iOS device (arm64), iOS simulator (arm64 and x86_64),
                          macOS (arm64 and x86_64)
    Package.swift         for the Swift Package Manager
```

The libraries are static.

## Add it to a project

In Xcode, drag `Hydra.xcframework` into the project. In the target, under
**General**, set it to **Do Not Embed**.

Or use it as a local Swift package:

```swift
.package(path: "third_party/libhydra-apple")
```

Then write `import Hydra`. You need no bridging header.

## Use it from Swift

[Language bindings](bindings.md#swift) has a complete `Engine` class with an
`AsyncStream` of events. Two rules matter most:

- **Compare codes with `.rawValue`.** Functions return a `UInt32`, and the constants
  are enum values. `code == HYDRA_OK` does not compile, `code == HYDRA_OK.rawValue`
  does.
- **Free with hydra's own functions:**

```swift
func snapshot(_ engine: OpaquePointer, _ job: hydra_job_id_t) -> (String, UInt64)? {
    var snap = hydra_job_snapshot_t()
    guard hydra_job_get_snapshot(engine, job, &snap) == HYDRA_OK.rawValue else {
        return nil
    }
    defer { hydra_job_snapshot_free(&snap) }
    let name = snap.file_name.data.map { String(cString: $0) } ?? ""
    return (name, snap.progress.bytes_downloaded)
}
```

## App life cycle

| When | Do |
|---|---|
| The app starts | Create the engine with a `state_path`, call `hydra_engine_restore`, and start the jobs you want. |
| The app goes to the background | Ask for background time and call `hydra_engine_snapshot`. |
| The background time ends | `hydra_engine_shutdown`. It pauses the jobs and saves them. |
| The app comes back | Create a new engine and restore. An engine cannot start again after a shutdown. |

```swift
var task = UIBackgroundTaskIdentifier.invalid
task = UIApplication.shared.beginBackgroundTask(withName: "hydra") {
    _ = hydra_engine_shutdown(engine, 2_000)
    UIApplication.shared.endBackgroundTask(task)
    task = .invalid
}
_ = hydra_engine_snapshot(engine)
```

This gives you some seconds, not minutes. For a download that must go on while the
app is suspended, use a background `URLSession`. That transfer belongs to the
system, and hydra has no part in it.

## Where to save

`output_path` is a file path:

```swift
let path = FileManager.default
    .urls(for: .documentDirectory, in: .userDomainMask)[0]
    .appendingPathComponent("big.iso").path
```

The Application Support folder may not exist yet. Create it before you use it for a
download.

For a place that the user chose, call `url.startAccessingSecurityScopedResource()`,
give `url.path` to hydra, and stop the access after the last event of the job.

Set `isExcludedFromBackup` on large files that should not go into the iCloud backup.

## Low Power Mode

Hydra does not read any setting of the device. Tell it:

```swift
var policy = hydra_runtime_policy_t()
_ = hydra_runtime_policy_init(&policy)
if ProcessInfo.processInfo.isLowPowerModeEnabled {
    policy.power_mode = HYDRA_POWER_BATTERY_SAVER.rawValue
}
_ = hydra_engine_set_policy(engine, &policy)
```

`allow_cellular` has no effect in version 1.0.0. To stop on a mobile network, watch
`NWPathMonitor` and pause the jobs yourself. See
[the policy table](recipes.md#save-power-and-data-on-a-phone).

## Network rules

App Transport Security does not apply, because hydra does not use `URLSession`. It
also allows `http://`, so check the URL yourself if your app must use only HTTPS.

Hydra has its own copy of the Mozilla certificate list. A certificate from a profile
on the device is not trusted.
