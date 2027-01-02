# wave64 w12 review: background camera enumeration and open audit

Scope: every shipped process - desktop GUI, agent (Windows tray, macOS tray,
startup watchers), overlay, camera crate - audited at HEAD `770c33f1` for any
remaining background camera enumeration or open, plus the preview release paths
and the constraints w1 (restore on-demand enumeration) must respect.

Base drift check: `git diff 6b3e5048..HEAD` shows zero changes under
`crates/gearport-camera`, `crates/gearport-desktop/src/features/camera`,
`crates/gearport-agent/src/tray*.rs`, `crates/gearport-agent-core/src/watchers`
(the only diffs in those trees' vicinity are G710, updater and replay tests).
The wave63 w11 review conclusions therefore hold for head as-is; every citation
below was re-verified against the current files, not carried over blindly.

## P0

None. No process opens a camera capture session in the background. Nothing
raises a Camera permission prompt without a user action.

## Findings

### Confirmation of the wave63 P1-1 state (owned by w1, listed for the record)

The desktop still has no production camera enumeration path:

- `crates/gearport-desktop/src/runtime.rs:89` - startup `Sources.cameras: &[]`.
- `runtime.rs:466` - `apply_agent_snapshot(snapshot, &self.resolver, &[])`.
- `runtime.rs:564-568` - `refresh_inventories(..., &[])` (the `cameras` parameter
  is the last argument, see `state/inventory.rs:67-72`).

No non-test caller of `gearport_camera::enumerate_cameras` exists in the desktop
crate (workspace-wide search: hits are only the agent tray, the CLI commands,
and inside the camera crate itself). The IPC snapshot carries no camera list -
only the runtime `camera_active` bool (`crates/gearport-ipc/src/ipc.rs:348-350`)
- so feeding camera records is purely a GUI-side concern. This is w1's task;
this review adds no new finding here beyond confirming nothing regressed on top
of it.

### macOS agent tray still scans at startup and on every menu open (unchanged, metadata-only)

- `crates/gearport-agent/src/tray.rs:846` - `install_status_item` starts
  `scan_cameras` when the agent boots.
- `tray.rs:356` - the menu delegate rescans each time the menu opens
  (`menuNeedsUpdate:`).
- `tray.rs:600-633` - `scan_cameras` runs `enumerate_cameras()` +
  `cameras_in_use()` on a blocking thread, overlap-guarded by the `CAMERAS`
  `scanning` flag, and rebuilds the menu only when the list changed.

Same character as wave63 P2-1: AVFoundation device list plus the in-use flag,
metadata only, no capture session, no permission prompt. Consistent with "camera
opens only on explicit action"; inconsistent with a blanket reading of
"background scanning removed" in the docs if the docs do not scope the claim to
the GUI. Wording belongs to the docs streams (w5), noted here for precision.

### Windows agent tray: clean

`crates/gearport-agent/src/tray_windows.rs` contains no camera references at
all (searched). No background enumeration or open on Windows agent startup.

### Agent camera watcher: pre-existing metadata poll, not enumeration

`crates/gearport-agent-core/src/watchers/camera.rs` polls CoreMediaIO device
properties (which clients run a stream) once per second, macOS only, spawned at
`crates/gearport-agent/src/startup.rs:329`. It powers camera-linked light
automation with a two-sample debounce (`INACTIVE_CONFIRMATIONS`,
watchers/camera.rs:16-22). It reads property metadata and never opens a device;
unchanged since wave63 where it was documented as an observation.

### Overlay: clean

`crates/gearport-overlay` mentions `DeviceKind::Camera` only in test fixtures
(`src/tests.rs:54,72`). The overlay links no camera code path.

### CLI: on-demand only

Enumeration happens solely inside explicitly invoked subcommands
(`cmd/camera.rs:83`, `cmd/devices.rs:284`, `cmd/list.rs:111`,
`cmd/snapshot.rs:26`). No daemon or background mode. Fine.

## Preview release paths verified

- Lifecycle switch: `features/camera/preview.rs:193-215` - `set_target` sets
  `PreviewLifecycle::Stopped`, resets modes/link, drops the GPU frame texture
  (`drop_frame`, :219-223) before any new stream work, so leaving the tab
  releases handles immediately rather than at next render (render may never run
  again).
- Every non-camera route points the preview at nothing: `app.rs:897` and
  `app.rs:920` call `set_target(None)`; the camera tab resolves
  `record.capture_id` (`app.rs:855-866`) and passes it only while the tab is
  active (`app.rs:167` gates the tab on `kind == DeviceKind::Camera`).
- Dropping the streaming state drops `Box<dyn PreviewStream>`, i.e. the backend
  stream object; platform teardown details were audited in wave63 w11
  ("Verified clean") and none of that code changed since.
- Failure retry is bounded by visibility, not a timer that outlives the tab:
  preview re-attempts every 2 s (`preview.rs:69,336`) and controls re-read every
  2 s (`controls.rs:48,319`); both stop when the tab goes away because render
  stops driving them. Each attempt opens and releases the device.
- Controls hardware access stays gated behind the Check click: `armed` is set
  only in `check()` (`controls.rs:228-232`) and every read path tests
  `armed` (`controls.rs:873-874`).
- The macOS consent poll is capped: 250 ms ticks, `TICKS_MAX = 2400` (10
  minutes), metadata reads only (`state/camera.rs:19-32`).

## What w1 must not break (constraints extracted from the current code)

1. **`capture_id` stability.** Preview targets resolve through
   `DeviceRecord::capture_id` (`state/devices.rs:567` copies
   `Camera::unique_id`; the comment at `:531` explains it is the OS open id and
   deliberately not the config key). A refresh that rebuilds records must keep
   `capture_id` present and correct, or a visible preview loses its target.
2. **Enumerate off the UI thread.** `build_device_list`
   (`state/devices.rs:397`) documents that the caller enumerates off the UI
   thread; w1's on-demand spawn into `background_executor` must feed results
   back on the main thread via the state update API.
3. **One enumeration per explicit action.** Cache the produced `Camera` list in
   state and re-feed it on subsequent `refresh_inventories` calls instead of
   re-spawning `enumerate_cameras()` from every refresh tick; a naive "enumerate
   inside refresh_devices" would recreate the periodic-scan behavior at a lower
   frequency, exactly what commit `1450d6ca` removed.
4. **Identities will not resurrect.** `persist_identities` skips records whose
   `capabilities` and `light_capabilities` are both `None`
   (`state/inventory.rs:718`), and `camera_record` sets both to `None`
   (`state/devices.rs:539+`). Camera cards live and die with the in-memory
   record list; w1 should not plan persistence-based restoration, and should not
   "fix" the skip as a side effect.
5. **Permission-row gating depends on records existing.**
   `has_camera()` (`state/camera.rs:~52`) drives the camera permission row; it
   becomes true automatically once w1 installs records - no separate wiring
   needed, but a regression that empties `records` on tab exit would hide the
   row again mid-flow.
6. **Keep `set_target` semantics.** Any new "list loaded" event must not force
   `set_target` calls from render outside the camera tab; the invariant is that
   only the camera tab's render supplies a `Some(target)`.
7. **Do not touch the tray scan as part of this work.** The macOS tray scan is
   pre-existing, metadata-only and overlap-guarded; changing it belongs to its
   own decision, not to restoring GUI enumeration.

## Test evidence

- `./cargo-msvc.cmd test -p gearport-camera` at this HEAD: 85 passed, 0 failed,
  1 ignored. Matches the wave63 baseline; the camera crate is unchanged.
- Static verification only otherwise; this stream made no source edits.

## Verdict

No remaining background camera enumeration or open in any shipped process
beyond the documented macOS tray metadata scan (unchanged, benign). The only
live gap is the known one: the desktop has no on-demand enumeration path, so the
camera UI is unreachable until w1 lands. Release paths, gating and caps are
clean and unchanged.