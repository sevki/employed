# employed

A dependency-free Rust library for inspecting local device-management signals.

```rust
match employed::device_signal() {
    Ok(signal) => println!("{signal:?}"),
    Err(error) => eprintln!("Could not inspect device: {error}"),
}
```

The result is evidence, **not proof of corporate ownership or current management**:

- macOS: runs `/usr/bin/profiles status -type enrollment` and reports the MDM
  enrollment status and optional server.
- Windows: runs `dsregcmd /status` and reports its optional MDM discovery URL.
  [Microsoft notes](https://learn.microsoft.com/en-us/entra/identity/devices/troubleshoot-device-dsregcmd)
  that an MDM URL may be present even when the device is not managed.
- Linux: checks whether Fleet's standard `/etc/default/orbit` configuration file
  exists. It does not read the file, which can contain an enrollment secret.
  The file indicates an agent installation, not successful or current enrollment;
  custom installations and other management systems may not have it.

Missing signals do not mean a device is personal or unmanaged. Errors, including
permission errors and unrecognized command output, are returned to the caller.
No data is transmitted or collected by this library.