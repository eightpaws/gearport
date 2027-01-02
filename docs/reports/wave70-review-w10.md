# wave70 w10 review: camera startup enumeration - risks and constraints

Read-only review at HEAD `7a146a2c` (branch `wave70/w10`). Scope: the w1 brief
in `tasks.md` ("Camera automatic visibility on app start") - what must stay
explicit, where the startup flow can break, and a verdict on the plan. Files
traced: `runtime.rs`, `app/widgets.rs`, `app/home.rs`, `state/camera.rs`,
`crates/gearport-camera/src/lib.rs`, `uvc_macos.rs`, `uvc_windows.rs`,
`capture_windows.rs`, plus `wave67-review-camera-enumeration-visibility.md`
(the previous review of this exact surface; wave68 implemented its P1 fixes).
w1's worktree is still at the base commit - no code to audit yet, so this
reviews the plan against the current architecture.

## Verdict on the w1 plan

Sound, and safe as long as it stays inside three rails:

1. metadata-only enumeration through the existing channel and task slot,
2. exactly one scan per launch, no timers, no retries on empty results,
3. nothing permission-, stream-, or seize-related added to the startup path.

The plan meets all three as written. The findings below are the places an
implementation can drift off them, each tied to code that exists today.

## R1. Enumeration is metadata-only - the privacy case holds

`enumerate_cameras()` (`crates/gearport-camera/src/lib.rs:377`) is pure
metadata on every platform, and none of the three backends opens a device:

- macOS (`lib.rs:401-427`): IORegistry serials by location - explicitly
  documented "no device open" (`uvc_macos.rs:335-339`) - plus a UVC metadata
  enumerate. No AVCaptureSession, no TCC prompt; the Camera-permission prompt
  stays on the preview/open path only (`capture_macos.rs:210-231`). Camera
  LED cannot light from enumeration.
- Windows (`uvc_windows.rs:111-117`): DirectShow moniker enumeration under a
  balanced COM apartment; non-USB sources dropped. Enumerating video-input
  device interfaces does not send IRPs to the camera and does not initialize
  capture.
- Linux: sysfs/backend enumeration, same shape.

So a startup scan triggers no OS privacy UI on any platform. w1 must keep it
that way: no `request_camera_access()`, no authorization poll
(`state/camera.rs:15-45`), no `start_stream`/`capture_frame`, no UVC control
reads at startup.

### Kaspersky / antivirus exposure

CHANGELOG 0.1.x already records the incident class: "Windows camera: access is
requested only on explicit action; antivirus (e.g. Kaspersky) may ask once".
AV heuristics watch for webcam-API activity from desktop apps. Startup
enumeration is far lighter than the open path (no media Foundation init, no
device handle), but it is still *automatic* webcam-API activity at launch -
exactly the shape AV products flag. Mitigations to hold:

- reuse the single existing `camera_load` slot (`runtime.rs:163-165, 192-209`)
  so the process performs one enumeration per launch, ever; a second parallel
  scan path would double both AV exposure and IOKit/DShow churn;
- never turn it into a periodic poll - the contract forbids it and the runtime
  comment at `runtime.rs:163-164` documents the invariant;
- if an AV product blocks or delays the COM/IORegistry call, `enumerate`
  returns an empty vec (there is no `Result`); treat that as "none found",
  log at debug level, and do not retry.

## R2. What must stay explicit (do-not-cross list)

- Opening the preview / starting a stream / capturing frames (macOS
  `AVCaptureSession` + format lock, Windows MF open) - user action only.
- UVC control reads/writes and seizes. `USB_QUIESCE` (`lib.rs:362-369`)
  serializes control seizes against enumeration; the startup scan takes it
  briefly on macOS, which is fine next to a fresh launch, but w1 must not add
  any control-path work to startup.
- `request_camera_access` and its poll - user-triggered only (unchanged).
- The permission page rendering stays gated on `has_camera()`
  (`state/camera.rs:51-58`) - unchanged; startup enumeration will now feed
  records through the same gate as a button click, which is correct.
- Auto-opening anything when a camera record appears: no tab switch, no window
  focus. A card appearing under Gallery is the whole feature. (w8's "Check
  camera" remains the only path into preview.)

## R3. Startup-flow specifics (where this can break)

1. **Deduplication already exists - occupy the same slot.** Button clicks send
   `AssetCommand::RefreshCameras` (`widgets.rs:187-191`); the runtime guards
   with `camera_load.is_none()` (`runtime.rs:194`). If startup enumeration
   spawns its own independent Task instead of using this slot, a button click
   during the startup scan starts a second concurrent scan. Result stays
   consistent (last writer wins, `refresh_devices` is idempotent) but you pay
   doubled AV/IOKit exposure and duplicate state events. Recommended shape:
   schedule the startup scan through the identical guard, e.g. queue one
   `RefreshCameras` at loop start or set `camera_load` before entering the
   loop - then button-click coalescing comes free.

2. **"Scanning" vs "finished empty" needs real state, not inference.** Today
   `camera_discovery_pending` (`home.rs:122-131`) infers "not scanned yet"
   purely from "devices exist, none is a camera". With a startup scan, that
   heuristic conflates three states: running, finished-with-records,
   finished-empty (failure looks identical - `enumerate` has no error type).
   The contract keys `camera.loading` / `camera.found` / `camera.none` imply
   AppState must carry an explicit scan-state enum (Idle/Running/Found/Empty,
   updated by the runtime arm). Otherwise `camera.none` either flashes before
   the first scan completes or never shows after an empty result. Keys belong
   to w6; w1 consumes them.

3. **Two guard tests invert - update them in the same commit.**
   `runtime.rs:732-750 a_fresh_runtime_enumerates_nothing` asserts and
   documents "startup ... never fill these"; `widgets.rs:176` says "never at
   startup"; `home.rs:119-121` says "nothing scans at startup". All three are
   inside w1's allowed files and must be rewritten to the new policy
   (exactly-one-startup-scan), or CI enshrines the old contract against the
   new behavior. Do not delete the tests' spirit: they should now pin "one,
   and only one, scheduled at startup; zero periodic".

4. **Resolver ordering self-heals - no special handling needed.** A startup
   scan can finish before the initial `AssetResolver` load; cards built with
   the empty resolver may lack art. `on_resolver_loaded` rebuilds devices with
   stored `self.cameras` (`runtime.rs:523-526`), and every agent snapshot does
   too (`refresh_devices`), so art lands on the next rebuild. w2's bundled
   pid-081b fallback covers the common case regardless.

5. **Agent independence is a feature - preserve it.** Cameras never ride IPC:
   the GUI drives USB directly and `Runtime.cameras` survives agent snapshots
   and even `AgentLink::Unreachable`. Startup enumeration must not be gated on
   agent connectivity, or a broken agent hides cameras too.

6. **Keep the spawn on the background executor.** Windows enumeration enters a
   COM apartment and enumerates monikers; macOS takes `USB_QUIESCE`. Both are
   blocking-ish; the existing `cx.background_executor().spawn(...)` shape
   (`runtime.rs:195-197`) is correct - startup must not run any of it on the
   UI thread or before first paint.

7. **Coalescing semantics for a mid-scan button click:** keep today's
   drop-the-repeat behavior (`runtime.rs:194`); wave67 P2-2 accepted it once a
   busy affordance exists, and the new `camera.loading` hint provides exactly
   that.

## R4. Tests w1 should ship

- Startup schedules exactly one enumeration (fake command channel or counter);
  clicking Find cameras while it runs adds none.
- Zero periodic scheduling: no timer arm exists/added; after completion,
  nothing re-scans without a click.
- State transitions: loading hint visible while Running (stable debug
  selector), `camera.none` after an empty result, records installed after a
  non-empty one (the middle leg wave67 P2-3 asked for - drive
  `on_cameras_loaded` with a fixture camera).
- Keep the existing widget test pinning one-command-per-click
  (`widgets.rs:404-430`).

Suggested stable debug selectors, to coordinate with w8 (same area):
keep `home-refresh-cameras` / `hint-find-cameras`, add one each for the
loading and empty hints (e.g. `camera-loading-hint`, `camera-none-hint`).

## Summary

The plan is right: one background metadata-only scan at launch through the
existing channel, button kept as explicit refresh, dedup via the existing
single-task guard. The real risks are all implementation drift - a second scan
path, an eager permission request, a preview auto-open, a retry loop - and the
silent ones are the inverted guard comments/tests and the missing
running/empty state distinction. Hold the R2 list and update R3.3's guards in
the same commit, and this ships cleanly.