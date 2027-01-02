# wave63 w11 review: camera explicit action and handle release

Scope: `crates/gearport-desktop/src/runtime.rs`, `crates/gearport-desktop/src/features/camera/**`,
`crates/gearport-camera/**`, plus the camera-touching callers needed to judge them
(app.rs detail routing, state/inventory persistence, agent tray and watchers).
Base compared: `D:/work/gearport` at `6b3e5048` - identical to this worktree's HEAD,
clean tree, so the review is of head as-is with no drift between base and branch.

Method: static trace of every production call path into `gearport_camera`, handle-lifecycle
audit of all three platform backends, plus targeted tests (results at the bottom).

## P0

None. Nothing opens or captures from a camera in the background anywhere in the
shipped processes; no privacy or handle-exhaustion risk found.

## P1

### P1-1. The desktop GUI has no production camera enumeration path at all - the whole camera UI is unreachable

Commit `1450d6ca` ("fix: no background camera scanning") deleted the periodic scan
(`CAMERA_SCAN_PERIOD`, `camera_probe`, `on_cameras_scanned`) and replaced its feeds
with empty slices. No on-demand replacement was ever added (`7f5a2e76` only added the
armed Check gate on top), so in production no code path enumerates webcams:

- `runtime.rs:89` - `Sources.cameras: &[]` at startup.
- `runtime.rs:466` - `apply_agent_snapshot(snapshot, &self.resolver, &[])`.
- `runtime.rs:564-568` - `refresh_inventories(..., &[])`.
- These are the only non-test callers; every other producer of a `Camera` slice is
  `#[cfg(test)]` (`app/detail.rs:1458`, `app/home/unified.rs:367-373`).
- `state.rs:152-153` documents that cameras "never come over IPC", and the agent
  snapshot indeed carries no camera list (only the `camera_active` bool,
  `gearport-ipc/src/ipc.rs:348-350`).

Consequences, all load-bearing gates reading the same empty record set:

- `state/devices.rs:425-431` - `build_device_list` still expects "the caller
  enumerates them off the UI thread"; no caller does. Its comment is stale.
- `app.rs:167-168` - the Camera tab exists only for a record with
  `kind == DeviceKind::Camera`; no such record can exist.
- `app.rs:857-864` - preview `set_target` needs the record's `capture_id`; always
  `None`, so no stream can start.
- `features/camera/controls.rs:238-244` - `active_camera` returns `None`, so the
  armed Check button (`controls.rs:890-895`) is a silent no-op.
- `state/camera.rs:51-58` - `has_camera()` is false, so
  `windows/settings/permissions.rs:80-87` hides the camera permission row too.
- Identities cannot resurrect cards either: `persist_identities` skips records with
  no capabilities (`state/inventory.rs:718-720`) and `camera_record` sets both
  `capabilities` and `light_capabilities` to `None` (`state/devices.rs:570-572`),
  so camera identities were never persisted, before or after the change.

Contradicted claims about shipped 0.1.2 behavior:

- `CHANGELOG.md:15-17`: "список и открытие камеры происходят только по явному
  действию (вкладка камеры, Check/Refresh)". There is no list, and no action that
  produces one.
- `docs/USAGE.md:36-41`: same promise ("список камеры и её открытие ... по явному
  действию").

This is either a functional regression (the fix should restore enumeration as an
explicit on-demand action - e.g. a Refresh trigger spawning
`gearport_camera::enumerate_cameras` on the background executor and feeding
`refresh_inventories`, which keeps the "no periodic background scan" guarantee) or
an intentional deferral that CHANGELOG/USAGE must then state honestly. Either way
the release notes and the code disagree; resolution belongs to the maintainer
(w8 owns the doc wording). Not P0 because nothing privacy-relevant regresses - the
feature is simply dead.

## P2

### P2-1. The agent's macOS tray still enumerates cameras at startup and on every menu open

- `gearport-agent/src/tray.rs:842-847` - `install_status_item` starts a scan when
  the agent boots ("The first camera scan starts here").
- `gearport-agent/src/tray.rs:352-359` - the menu delegate rescans each time the
  menu opens.
- `gearport-agent/src/tray.rs:597-633` - `scan_cameras` runs
  `enumerate_cameras()` + `cameras_in_use()` on a blocking thread, guarded
  against overlap.

The scan is metadata-only (AVFoundation device list and in-use flag; it opens no
capture session and raises no Camera prompt - `gearport-camera/src/lib.rs:385-398`
and the tray module docs say so explicitly), so it is consistent with "camera
opens only on explicit action". It does contradict a blanket reading of
"фоновое сканирование убрано" in `CHANGELOG.md:15` / `docs/USAGE.md:36`: true for
the GUI, not for the macOS agent tray. Recorded so w8 words the docs precisely.
The Windows tray has no camera scan (`tray_windows.rs` is clean).

### P2-2. Windows `MODES` cache entries are never evicted for cameras that went away

`capture_windows.rs:229` - process-global `MODES: HashMap<unique_id, StreamModes>`;
an entry is removed only at the start of the next open of the same id
(`:422-423`) and rewritten after a successful read (`:430`). A camera unplugged
after being opened leaves its entry for the process lifetime, and every port move
produces a new capture id, so long sessions accumulate small dead entries. Bounded
and tiny (a mode list per id seen); an eviction on enumeration diff or a size cap
would close it, optional.

## Observations (not findings)

- Retry polling: the preview re-attempts a failed open every 2 s and the controls
  panel re-reads on the same cadence while their tab is on screen
  (`preview.rs:65-69,334-352`; `controls.rs:317-335` with its own `RETRY_INTERVAL`).
  Both stop when the tab goes away (render stops driving them) and each attempt
  opens and releases the device. Documented tradeoff ("a camera left busy costs
  one activation attempt every couple of seconds"). Two concurrent pollers can
  race the same busy camera; the loser surfaces the usual error placeholder and
  releases its handles, so no leak, just contention noise.
- `migrate_legacy_camera_key` persists config synchronously from render, once per
  panel open and only when legacy keys exist (`controls.rs:266-270` into
  `state/camera.rs:173-197`). Acknowledged in the comment; bounded disk write.
- The macOS consent-poll after the explicit request click is capped: 250 ms ticks,
  10-minute ceiling, metadata reads only (`state/camera.rs:16-45`).

## Verified clean - no gaps found

- Preview lifecycle and release: the stream lives only while the selected camera's
  Camera tab is on screen; every other route calls `set_target(None)`
  (`app.rs:853-866,895-897,918-920`); `set_target` drops the session, the repaint
  pump and the GPU texture before any new work (`preview.rs:193-223`). Dropping
  the streaming state drops `Box<dyn PreviewStream>`, i.e. the backend stream.
- Controls gate: a plain render touches no hardware; UVC reads happen only after
  the Check click (or a deferred deferred-open after a granted permission), on the
  background executor, serialized per camera (`controls.rs:873-898`,
  `controls/hardware.rs:57-97,164-167`).
- Windows COM/MF lifetimes: `ComApartment`/`MediaFoundation` guards pair
  `CoInitializeEx`/`CoUninitialize` and refcount `MFStartup`/`MFShutdown`
  (`com_windows.rs:38-128`); the reader thread releases the source reader and
  media source on every exit path, including cancellation checkpoints and the
  balanced `shutdown_source` when no reader took ownership
  (`capture_windows.rs:258-296,516-531,672-682`); device-source activation moves
  out every reference so unchosen ones release on drop, and the MF array plus
  symbolic-link strings are `CoTaskMemFree`d (`capture_windows.rs:608-668`).
- USB hub handle: opened per query, `CloseHandle` on drop
  (`usb_windows.rs:267-288,357-362`); CM buffers freed (`inventory.rs:529,649`).
- macOS: `SeizedDevice` closes the `USBDeviceOpenSeize` on drop
  (`uvc_macos/iokit.rs:336-397`); `IoObject`/`IoServices` are RAII over
  `IOObjectRelease` (`uvc_macos/iokit.rs:54-110`); `Session::drop` calls
  `stopRunning` (`capture_macos.rs:320-326`); `DeviceLock` pairs lock/unlock
  (`capture_macos.rs:340-360`); the sample-queue lifetime has a finalizer test
  (`capture_macos.rs:713-736`).
- Linux: `v4l::Device` fd RAII (`uvc_linux.rs:17`, `linux.rs:97`); stream drop
  signals the worker which tears the stream down - deliberately not joined because
  `VIDIOC_STREAMOFF` blocks ~600 ms, documented (`capture_linux.rs:387-398,458-481`).
- Caches bounded: the USB-link map is wholesale-replaced per scan, so detached
  cameras drop out (`usb_link.rs:147-162`).
- Agent camera watcher: 1 s CoreMediaIO property polling, macOS only, metadata
  for Litra light automation, never opens a device
  (`gearport-agent-core/src/watchers/camera.rs:1-6,61-104`, started at
  `gearport-agent/src/startup.rs:329`). Pre-existing feature, not enumeration.
- CLI enumeration (`cmd/camera.rs:83`, `cmd/devices.rs:284`, `cmd/list.rs:111`,
  `cmd/snapshot.rs:26`) runs only on explicit commands - fine.

## Test evidence

- `./cargo-msvc.cmd test -p gearport-camera` on this host: 85 passed, 0 failed,
  1 ignored (includes the apartment-balance and batch-write tests named above).
- `./cargo-msvc.cmd test -p gearport-agent-core camera`: 9 passed, 0 failed,
  968 filtered out (camera-use debouncer and camera-linked light tests).