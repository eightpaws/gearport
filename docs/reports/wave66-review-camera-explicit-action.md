# wave66 w10 review: camera explicit-action path safety audit

Scope: commit 3ac4b420 (`feat(camera): restore explicit on-demand camera
enumeration from home and controls`) at branch head ce45ba3b, worktree
D:/work/gearport-wt/w10. Read-only audit of the on-demand enumeration path:
startup behavior, periodic/timer scans, concurrency, handle release, and
render-loop risk. Prior baselines: wave63 w11 and wave64 w12 reviews
(`docs/reports/wave63-review-camera-explicit-action.md`,
`wave64-review-camera-background-audit.md`); every citation below was
re-verified against the current files, not carried over.

Base drift check: `git diff 3ac4b420..HEAD` touches none of
`crates/gearport-camera`, `crates/gearport-desktop/src/runtime.rs`,
`features/camera`, `app/home.rs`, `app/widgets.rs`,
`services/assets/sync.rs`, `state/`. The audited code is what HEAD ships.

## P0

None. Nothing enumerates or opens a camera at startup, on a timer, or on an
agent snapshot. No capture session starts without the user looking at it.

## P1

None.

## Findings

### P2-1: dead enumerate branch in the controls-panel Check handler

`crates/gearport-desktop/src/features/camera/controls.rs:894-904`. The
comment claims "With no camera record yet, this click is the explicit request
to enumerate cameras once", guarded by
`Self::active_camera(cx).is_none()`. But the same render pass returns an
empty `div()` before the button exists whenever `active_camera` is `None`
(`controls.rs:866-873`): the panel resets its state and renders nothing when
no camera record is selected. So the button is only ever visible when
`active_camera` is `Some`, and the `is_none()` branch inside `on_click` is
unreachable in practice (only a render-to-click state race could hit it).

Consequence: the "first click enumerates" story inside the controls panel is
not how the code behaves. The real first-entry point is the home header
button (`app/home.rs:99` -> `app/widgets.rs:177-188`). The dead branch is
harmless (`check()` also no-ops without a record, `controls.rs:229-232`), but
the comment misdescribes the flow and the branch invites a future reader to
"fix" the wrong layer. This matches the defect shape w2 was asked to fix;
flagged here for the record since w10 is read-only.

Suggested resolution (w2 territory): drop the `is_none()` branch and let the
home header own first entry, or move the enumerate-on-no-record affordance
into the empty-state render instead of behind an unreachable guard.

### P2-2: no automated test for the new command path

Commit 3ac4b420 adds no test coverage for `AssetCommand::RefreshCameras`
handling (workspace-wide search: the variant appears only in `sync.rs:273`,
`runtime.rs:193`, `widgets.rs:185`, `controls.rs:901`; zero test hits). The
two invariants worth locking down are testable without GPUI plumbing if the
decision logic gets a seam:

- startup state carries `cameras: &[]` (`runtime.rs:84-92`,
  `Runtime::new` at `runtime.rs:321`) and snapshots merge `self.cameras`
  (`runtime.rs:486`), so an empty list stays empty until a command lands;
- the single-flight guard (`runtime.rs:194`, `if camera_load.is_none()`)
  drops repeat clicks while one enumeration is in flight.

Per the workspace rule "behavior change needs a test", this is a gap, though
a low-risk one given the guards are structural (an `Option<Task<...>>` that
is only written from one match arm).

### Observations (no action required)

- Startup: no enumeration. `initialize_window_and_state` builds state with
  `cameras: &[]` (`runtime.rs:89`); `Runtime::cameras` starts `Vec::new()`
  (`runtime.rs:321`); the only `enumerate_cameras()` call site in the whole
  desktop crate is the `RefreshCameras` arm (`runtime.rs:193-198`). Workspace
  grep confirms every other caller is CLI (`cmd/camera.rs:83`,
  `cmd/devices.rs:284`, `cmd/list.rs:111`, `cmd/snapshot.rs:26`) or the
  agent tray (pre-existing, audited clean in wave64).
- Periodic scans: none. The runtime `select!` loop (`runtime.rs:169-228`)
  spawns camera work only from the command arm; there is no timer arm for
  cameras. The host audio scan remains `#[expect(dead_code)]`
  (`state/camera_audio.rs:23-24`, "disabled in 0.1.2"), so nothing polls in
  the background.
- Concurrency: single-flight is correct. A second click during an in-flight
  enumeration is ignored (`runtime.rs:194`); on completion `camera_load`
  resets to `None` (`runtime.rs:207`) so the next explicit click re-arms.
  Results replace wholesale (`runtime.rs:582-585`), so an enumeration that
  finds nothing clears stale camera records - correct unplug semantics.
- Snapshot races: a snapshot landing mid-enumeration merges the previous
  (possibly empty) list; `on_cameras_loaded` -> `refresh_devices`
  (`runtime.rs:582-596`) reinstalls the fresh list afterwards. No loop:
  `refresh_devices` never sends an `AssetCommand`, and events emitted from
  state cannot re-trigger the command arm.
- Handle release: unchanged since wave63/64 verified it clean. Preview
  lifecycle still keyed off `set_target` per render
  (`features/camera/preview.rs` module docs, `app.rs:854-866`); leaving the
  camera tab passes `None` and drops the backend stream. The Controls panel
  read stays gated behind the Check click (`armed`, `controls.rs:227-236`,
  `874-906`).
- Platform enumerate internals: macOS reads IORegistry metadata plus the
  AVFoundation device list under `USB_QUIESCE` (`gearport-camera/src/lib.rs:401-427`),
  Windows enumerates DirectShow monikers under a scoped COM apartment
  (`uvc_windows.rs:114-125`, `com_windows.rs:38-61`). One nuance for doc
  precision: Linux `cameras()` probes formats by opening each V4L2 node
  `O_RDWR|O_NONBLOCK` (`linux.rs:120-127` via v4l 0.14 `with_path`), closing
  the fd on drop. That is a brief metadata open, not a capture session - no
  stream, no LED, no permission prompt - and it is pre-existing gearport-camera
  behavior shared with the CLI, not something 3ac4b420 introduced. Docs that
  say enumeration "never opens a device" should scope that to capture
  sessions.
- Copy nit: the home header button tooltip is `tr!("camera.camera")`
  (`widgets.rs:181`), which renders the bare word "Camera" as the tooltip of
  a Refresh button. Cosmetic; owner is the i18n/docs streams.

## Verdict

The on-demand path at 3ac4b420 is safe as shipped: enumeration happens only
from an explicit user action, at most one at a time, off the UI thread, with
results installed through the normal state-update path; no startup,
timer, snapshot, or render-driven enumeration exists, and camera hardware is
still opened only while the user looks at the preview or asks for a control
read. Two P2 gaps: an unreachable-and-misleading enumerate branch in the
controls panel (w2's fix surface) and missing test coverage for the new
command handling.