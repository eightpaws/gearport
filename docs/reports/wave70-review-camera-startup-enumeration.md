# wave70 w15 review: camera detail/preview flow and startup enumeration

Scope: trace the current camera card -> detail -> preview flow end to end, explain
why the camera card only appears after "Find cameras", and pin down what the
startup enumeration (w1) must do. Read-only review at HEAD `7a146a2c`
(branch `wave70/w15`). Files traced: `runtime.rs`, `app/widgets.rs`,
`app/home.rs`, `app/home/unified.rs`, `app.rs`, `app/detail.rs`,
`state/inventory.rs`, `state/devices.rs`, `state/camera.rs`,
`features/camera/**`, `services/assets/sync.rs`,
`crates/gearport-camera/src/lib.rs` (+ platform backends),
`crates/gearport-agent/src/tray.rs`.

Prior baselines: `wave66-review-camera-explicit-action.md` and
`wave67-review-camera-enumeration-visibility.md`. Every citation below was
re-verified against the current head; neither prior finding was carried over
blindly.

## The trace, step by step (verified at this head)

### Leg 0 - startup fills nothing

1. `runtime.rs:163-165`: the comment states the contract outright - "One
   explicit on-demand camera enumeration at a time; it starts only from
   `AssetCommand::RefreshCameras` and never from a timer."
2. `Runtime::new` initializes `cameras: Vec::new()` (`runtime.rs:~321`) and the
   initial `Sources` carries `cameras: &[]` (`runtime.rs:89`).
3. Agent snapshots cannot fill it: `apply_agent_snapshot` merges the runtime's
   stored `&self.cameras` (`runtime.rs:486`), which stays empty. The HID++
   inventory path never produces camera records - cameras are UVC, discovered
   on a parallel path (`state/devices.rs` comment above `build_device_list`).
4. The invariant is locked by test `a_fresh_runtime_enumerates_nothing`
   (`runtime.rs:~733-746`): a fresh runtime knows of no cameras, and
   "cameras wait for an explicit user request".

So at launch the device list physically contains zero `DeviceKind::Camera`
records. That is the whole root cause: there is no bug in the plumbing - the
only writer of `Runtime.cameras` is the completed `RefreshCameras` task.

### Leg 1 - the button is the only trigger

5. `find_cameras_button` (`app/widgets.rs:180-194`, id `home-refresh-cameras`,
   placed in the Home header at `app/home.rs:99`) sends one
   `AssetCommand::RefreshCameras` over the `AssetControl` global channel per
   click; a missing global drops the click harmlessly (both behaviors tested at
   `widgets.rs:~389-446`).
6. The runtime event loop handles it (`runtime.rs:192-198`): if no scan is in
   flight (`camera_load.is_none()`), it spawns exactly one background
   `gearport_camera::enumerate_cameras()` task. Repeat clicks during flight are
   silently dropped (single-flight coalescing).

### Leg 2 - results become selectable records

7. Completion arm (`runtime.rs:206-208`) -> `on_cameras_loaded`
   (`runtime.rs:582-585`): stores the list, calls `refresh_devices` ->
   `AppState::refresh_inventories(inventories, standalone, resolver, cameras)`
   (`state/inventory.rs:67-74`).
8. `build_device_list` appends one `camera_record` per camera
   (`state/devices.rs:~430-433`, constructor at ~541): `kind: Camera`,
   `route: None`, `capture_id = Some(unique_id)`, `camera_pan_tilt` set. The
   merge (`merge_inventory_snapshot`) keeps these records across later agent
   snapshots because every snapshot re-passes the runtime's stored list.
9. Display: the gallery groups by kind with a dedicated `Camera` section
   (`app/home/unified.rs:17-27, 55, 72`). Empty groups are omitted, so before
   any scan there is simply no Camera section. Since commit `0681aad2` the Home
   header shows a standing hint (`camera_discovery_pending` +
   `camera_discovery_hint`, `app/home.rs:103-162`) whenever devices exist but
   no camera record does - discoverability is mitigated, but the card itself
   still only exists post-scan.

### Leg 3 - detail page and preview are explicitly gated

10. Selecting the card routes to the Device page. In `AppView::render`
    (`app.rs:853-866`) the preview target is computed per render:
    `Some(capture_id)` only when the active tab is `DetailTab::Camera` and the
    record is a camera; every other tab, route, or record passes `None`
    (`app.rs:896-920`), tearing the session down. The target is the OS capture
    id, not the config key.
11. `CameraPreview::set_target` (`features/camera/preview.rs:193+`) is the
    single lifecycle switch: opening a stream happens here, and macOS Camera
    permission deferral lives in `open_when_granted` / `start_deferred_stream`.
    Enumeration itself never requests permission and never opens a capture
    session.
12. UVC controls stay behind an explicit "Check" click (`controls.rs:check`,
    `armed` flag): only that click and the preview's play touch the hardware;
    a render never does.

### Platform safety of `enumerate_cameras` (what startup would inherit)

- Filter: Logitech VID only (`gearport-camera/src/lib.rs:377-383`).
- macOS: IORegistry + AVFoundation device-list metadata under `USB_QUIESCE`;
  no capture, no TCC prompt (verified in the wave66 audit, still true).
- Windows: DirectShow monikers under a scoped COM apartment
  (`uvc_windows.rs:114`), safe on the background executor.
- Linux: probes formats by briefly opening each V4L2 node `O_RDWR|O_NONBLOCK`
  (`linux.rs:~94-127`) and closing on drop - a metadata open, no stream, no
  LED, no prompt. Pre-existing shared behavior, not new risk.
- Precedent: the agent tray already runs the same enumeration on menu open
  (`gearport-agent/src/tray.rs:599-630`) as a metadata-only scan.

## Why "the card appeared only after Find cameras" - plain answer

Because enumeration is deliberate, single-writer, on-demand: `Runtime.cameras`
starts empty, only the `RefreshCameras` command fills it, agent snapshots pass
the stored (empty) list through, and the gallery hides empty groups. The
behavior is by design (commits `3ac4b420`, `3d153737`, `0681aad2` built the
explicit-action contract and its visibility hints), and wave67 P2-1 already
flagged the restart-amnesia symptom. Wave70 w1 changes the policy from
"never at startup" to "once at startup, metadata only" - which is compatible
with every safety property established in waves 63/64/66/67 as long as the
constraints below hold.

## What startup enumeration must do (requirements for w1)

1. One task, one writer. Reuse the existing `camera_load: Option<Task<...>>`
   slot and the `camera_load.is_none()` guard: spawn the startup enumeration
   into the same variable so a "Find cameras" click while it is in flight hits
   the existing coalescing branch for free. No second channel, no duplicate
   task type.
2. Metadata only. Call the same `gearport_camera::enumerate_cameras()`; do not
   open captures, do not request Camera permission, do not start any timer.
   The startup scan inherits the platform properties listed above - none of
   them prompts or seizes the camera.
3. No periodic loop. The "never from a timer" half of the contract stays;
   only the "never at startup" half changes. Update the comment at
   `runtime.rs:163-165` and the doc on `Runtime.cameras` accordingly, or the
   next reader will "fix" the new behavior back.
4. Results flow through the existing path. Feed completion through
   `on_cameras_loaded` -> `refresh_devices` so records merge, persist identity,
   and survive snapshots exactly as today. Do not add a parallel install path.
5. Feedback states. The wave70 locale contract adds `camera.loading`
   ("Looking for cameras..."), `camera.found` (count), `camera.none`. The
   runtime currently exposes no "enumerating" signal to the view layer -
   `camera_load` lives inside the `spawn` closure. w1 needs a small seam:
   either a boolean/enum field on `AppState` set when the task is armed and
   cleared on completion (an event keeps views reactive), or expose the pending
   state where `camera_discovery_pending` already reads. Render
   `camera.loading` while pending and `camera.none` on an empty result; keep
   `home-refresh-cameras` selector stable.
6. Preview and controls stay explicit. Nothing in leg 3 changes: `set_target`
   remains driven by the Camera tab being on screen, and the controls read
   remains behind the Check click. A startup scan that made the card appear but
   also opened a stream would regress the Kaspersky-sensitive contract that
   waves 63/64 established.
7. Failure semantics. An empty result must clear stale records (existing
   wholesale-replace behavior in `on_cameras_loaded` already gives correct
   unplug semantics); keep it.

## Test requirements (for w1, beyond the brief's three)

The brief asks for: startup schedules exactly one enumeration; no periodic
loop; preview/controls still explicit. Concretely:

- Extend the runtime-level test surface: the startup path must be observable
  without real hardware. Suggested seam: factor the arming decision
  ("should a scan start now, given `camera_load`") into a pure function the
  test can drive, then assert: startup -> armed once; click during flight ->
  still one; click after completion -> re-armed.
- Update `a_fresh_runtime_enumerates_nothing`: its assertion and message
  ("cameras wait for an explicit user request") encode the old policy and will
  fail or mislead once startup scans. Replace with the new contract statement,
  keeping the inventories/standalone assertions.
- Keep the middle-leg gap closed: wave67 P2-3 noted no test drives
  `on_cameras_loaded` with a fixture camera through to a record in the Camera
  group. The startup work touches exactly this leg; add that test now.
- Lock the leg-3 gate: a render with the Camera tab off-screen passes
  `None` (exists implicitly via `app.rs` logic; worth one explicit assertion
  if cheap), so "startup enumeration" can never be read as license to open a
  preview.

## Risks / notes for the other streams

- w8 (detail polish): the Camera tab is only reachable once a camera record
  exists; with startup enumeration the record should exist by first paint in
  the common case, but the tab flow must still tolerate the loading window -
  keep the hint states distinct from "no camera supported".
- w2 (asset wiring): camera cards fall back to the Eye glyph because cameras
  carry no depot asset (`home.rs:~698-708`); a pid-keyed bundled image slots
  into `camera_record`'s `resolver.resolve(&model_info, ...)` path
  (`devices.rs:~547`) - the model info already keys on the 4-hex pid, so pid
  081b (C310) resolution works without touching the record shape.
- Policy wording: this reverses a deliberately shipped contract
  ("expensive/slow discovery stays explicit"). The justifying distinction to
  write into the code comment: *discovery* (metadata enumeration, no prompt,
  no capture) may run once at startup; *capture* and *control reads* remain
  strictly user-initiated. Keeping that sentence next to the guard prevents
  future drift in either direction.

## Verdict

The flow is sound and fully traced: card absence pre-scan is the designed
consequence of a single-writer, command-triggered `Runtime.cameras`. Startup
enumeration is a safe, small policy change if - and only if - it reuses the
existing single-flight slot and completion path, stays metadata-only with no
timer, adds a pending/result feedback seam for the new locale keys, and leaves
leg 3 (preview/capture/controls) untouched. The two stale guards
(`runtime.rs:163-165` comment, `a_fresh_runtime_enumerates_nothing` test) must
be updated in the same commit as the behavior change.