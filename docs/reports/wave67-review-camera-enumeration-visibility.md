# wave67 w14 review: camera enumeration visibility

Scope: what a user sees today when no camera record exists, and whether the Home
header button actually reaches the runtime and refreshes the list. Read-only
review at HEAD `cd80f5de` (branch `wave67/w14`). Files traced:
`app/widgets.rs`, `app/home.rs`, `app/home/unified.rs`, `app.rs`, `runtime.rs`,
`state/inventory.rs`, `state/devices.rs`, `state/devices/presence.rs`,
`state/camera.rs`, `services/assets/sync.rs`, `main.rs`,
`crates/gearport-camera/src/lib.rs` (+ windows backend entry points).

## Verdict

The wiring is correct: the Home header button does reach the runtime, starts
exactly one background enumeration, and completed results become selectable
device records that survive agent snapshots. There is no plumbing bug in the
path. Every finding below is about the user not being able to *see* any of this
happen - which is precisely the reported complaint ("куда камера делась").

## Trace, step by step (verified)

1. Button: `widgets.rs:179-191` `refresh_cameras_button` - label
   `tr!("common.refresh")`, tooltip `tr!("camera.camera")`, camera glyph, placed
   in the Home header (`home.rs:99`, id `home-refresh-cameras`). Click sends
   `AssetCommand::RefreshCameras` over the `AssetControl` global channel; absent
   global the click is dropped harmlessly (both behaviors tested in
   `widgets.rs:406-446`).
2. Global installed at boot: `main.rs:156` `cx.set_global(AssetControl(...))`
   before `runtime::spawn`; the receiver feeds the event loop
   (`runtime.rs:59`, `Startup.asset_commands`).
3. Event loop: `runtime.rs:192-198` - the `RefreshCameras` arm spawns one
   background `gearport_camera::enumerate_cameras()` task, guarded by
   `camera_load.is_none()` so repeat clicks coalesce. Nothing else ever fills
   `Runtime.cameras`: startup builds it empty (`runtime.rs:321`), and agent
   snapshots carry no camera list (test `a_fresh_runtime_enumerates_nothing`,
   `runtime.rs:736-750`).
4. Completion: `runtime.rs:206-208` -> `on_cameras_loaded` (`runtime.rs:582`)
   stores the result in `self.cameras` and calls `refresh_devices` ->
   `AppState::refresh_inventories(inventories, standalone, resolver, cameras)`
   (`state/inventory.rs:67-74`).
5. Records: `build_device_list` appends one `camera_record` per camera
   (`state/devices.rs:430-431, 539-579`) - `kind: Camera`, `route: None`,
   presence `Listed(Online)`, reconcile key `cam-live:<capture id>`
   (`inventory_key`, `devices.rs:167-174`). Merge keeps them across later agent
   snapshots because the runtime re-passes its stored `self.cameras` on every
   snapshot (`runtime.rs:486`) and snapshots cannot evict them mid-scan.
6. Display: the gallery groups by kind with a dedicated `Camera` section
   (`unified.rs:17-27, 107-118`); cards fall back to an Eye glyph since cameras
   carry no depot hero image (`home.rs:643-655`); selecting a card opens a
   detail whose first tab is the live Camera preview (`app.rs:165-169, 857-863`).

Persistence claims from the wave brief hold: records survive selection changes
(reconcile by `inventory_key`, selection persisted by key) and agent snapshots
(runtime keeps `self.cameras`). Cameras deliberately earn no miss-grace
(`presence.rs:137-140`) because a port change yields a new capture id; that is
consistent, not a bug.

## Findings

### P1-1. Nothing tells the user the button exists, or that clicking did anything

- The only entry point is labeled "Refresh" with tooltip "Camera"
  (`widgets.rs:183-184`) among seven header actions; nothing names webcam
  discovery. A user who never hovered it cannot know cameras are findable.
- Empty groups are omitted from the gallery (`unified.rs:184-186`), so with no
  camera record there is no Camera section, no heading, no hint - the screen is
  indistinguishable from a machine with no webcam support at all.
- A click produces no transient state: the button is not disabled/spun during
  the scan, and when the scan finishes (found or not) nothing flashes, toasts,
  or focuses. If the result is empty the UI is byte-identical to before the
  click. Users conclude the app is broken and click repeatedly - each click is
  silently coalesced away while a scan is in flight (`runtime.rs:194`).

Fix direction (matches the wave brief for w5): rename to
`tr!("camera.find_cameras")` with the camera icon kept, add a busy affordance
while `camera_load` is live, and surface a result signal (count found, or a
hint when zero). An empty-state hint or Cameras-section stub with the same
action closes the discoverability hole when no camera record exists.

### P1-2. Only Logitech cameras ever appear, and the UI never says so

`gearport-camera/src/lib.rs:377-383` filters every enumerated camera to
`vendor_id == LOGITECH_VID`. A user with any other UVC webcam clicks the
button, gets an empty list, and receives zero explanation - the button is a
black hole for them, permanently. The doc comment documents the filter; the UI
does not. At minimum the tooltip/copy should say Logitech cameras; better, the
zero-result feedback from P1-1 should distinguish "no cameras at all" from
"found N non-Logitech sources, skipped".

### P2-1. Cameras vanish on every GUI restart with no reminder

By design there is no startup or periodic scan (`runtime.rs:163-165` and the
fresh-runtime test), so a user who found their camera last session sees the
gallery without it after relaunch and must remember to click the header button.
Camera identities are not persisted (`persist_identities` skips capability-less
records; nothing stores "known cameras"), so the app cannot even offer a stale
placeholder or a "Run Find cameras" prompt. Given the no-startup-scan contract,
the cheap mitigation is a persistent hint in the Cameras area ("webcams are not
scanned automatically - use Find cameras") rather than any automatic scan.

### P2-2. Coalescing swallows repeat clicks without a counter

`runtime.rs:193-198` drops `RefreshCameras` while a scan runs, and the widget
test enshrines one-command-per-click. Combined with P1-1 (no busy state) the
interaction reads as dead. If the button gains a pending state (P1-1), this
behavior is fine as-is; otherwise a queued rescan-after-current would match
user expectation better. Low priority once feedback exists.

### P2-3. Test gap: no runtime-level proof that a click yields visible records

Existing tests cover leg 1 (button -> one command, `widgets.rs:406-446`) and
leg 0 (fresh runtime enumerates nothing, `runtime.rs:736-750`), plus record
construction from camera slices in state tests. The middle leg - command
handled, `on_cameras_loaded` installs, `refresh_inventories` produces records
that land in the Camera group - is only asserted indirectly. A focused test
driving `on_cameras_loaded` with a fixture camera (or a fake enumerate task)
would pin the exact regression this wave is about.

### Observations (not defects)

- macOS enumeration is metadata-only and does not require Camera permission;
  the TCC prompt correctly stays on the preview path (`features/camera/preview.rs`
  header, `windows/settings/permissions.rs:517-524`). No privacy concern in the
  button path.
- Windows enumeration (`uvc_windows::enumerate`) drops non-USB sources and runs
  under a balanced COM apartment guard (`com_windows.rs`); the background-executor
  call site is safe.
- `has_camera()` (`state/camera.rs:51-58`) gates the permission UI on camera
  records existing, which is consistent with on-demand enumeration: no records,
  no permission page - another reason P1-1's discoverability fix matters (the
  permission affordance never appears before a successful scan).

## Summary for w5

The mechanism is sound; keep it (explicit single scan, no timers). The work is
presentation: name the action ("Find cameras"), show it is working, report the
outcome (including the Logitech-only filter), and leave a standing hint after
restarts. Suggested debug selectors to keep stable: `home-refresh-cameras`,
plus a new one for any pending/empty-state camera affordance.