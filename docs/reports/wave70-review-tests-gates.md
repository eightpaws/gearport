# wave70 w16 review: tests and gates for wave70, and what to verify before beta.4

Scope: read-only survey of the test surface each wave70 stream touches, the test
each stream must add, and the gate matrix (CI job mapping from `.agents/rules/ci.md`)
that decides what must be green before beta.4 ships. Traced at HEAD `7a146a2c`
(branch `wave70/w16`). No code was changed; nothing here was executed beyond
reading the tree. Commands marked "not run" stay unverified.

## Verdict

The repository already has strong per-area test anchors (G710 state/panel GPUI
tests, camera controls/preview tests, locale parity, IPC wire goldens), but three
structural gaps decide whether wave70 lands safely:

1. **Startup camera enumeration (w1) changes an intentionally explicit-action
   policy** that two ast-grep guards and three past review waves enforce. Its test
   burden is higher than a normal feature because the old behavior ("never from a
   timer") is itself asserted by design comments and prior audit history.
2. **G710 usage knowledge lives in two places today** (`gearport-legacy`'s
   audited `FUNCTION_KEY_USAGES` consumed by the agent through
   `validated_remap_table`, and a mirrored copy in `gearport-desktop/src/state/g710.rs`).
   w5's catalog makes this consolidation unavoidable; without it wave70 ships a
   third derivation.
3. **CI never runs `gearport-desktop` tests on Linux or Windows** (both test jobs
   use `--exclude gearport-desktop`; only the macOS leg uses `--all-targets`).
   Most wave70 tests live in that crate, so "CI is green" proves much less than
   usual for this wave. Local runs on the actual dev hosts are mandatory, not
   optional.

## Current test inventory (what already guards each area)

| Area | Existing coverage | Gap for wave70 |
|---|---|---|
| G710 state (`state/g710.rs`) | 14 unit tests: factory-table remap usages, clamping, target labels, agent status/rollback/backup parsing, issue mapping incl. confirmation gate, `is_g710_record` driver identity | Nothing tests per-layer tables (w3), active-layer sync from `m_keys_lit`, or persistence roundtrip |
| G710 panel (`features/g710/panel.rs`) | ~11 GPUI tests via `TestAppContext`: refusal surfacing, report parsing, LED bits, backlight clamp, game-mode nibble, picker wrap, rollback wording | None cover layer switching UI, assignment flow (click G-key then command), Apply payload contents, or the new debug selectors |
| G710 backend (`gearport-legacy/src/mapping.rs`) | 19 tests incl. `validated_remap_table` roundtrip, wrong-count rejection, out-of-set rejection | w5 extends the catalog (letters, digits, nav, media); needs catalog roundtrip + allowlist validation tests while keeping F1..F12 tests |
| Agent execution (`gearport-agent-core/src/g710.rs`) | Calls `gearport_legacy::validated_remap_table` (line 313); mock agent routes `run_g710` into the real executor (`mock_agent.rs:1612`) | If w5 widens accepted usages, agent-side acceptance tests must follow the catalog, not a frozen list |
| Camera runtime (`runtime.rs:163-208`) | Comment-enforced: enumeration starts only from `AssetCommand::RefreshCameras`, one at a time, "never from a timer". No automated test counts enumerations | w1 needs a test proving exactly one startup enumeration, dedup with an in-flight button refresh, and that preview/controls stay unopened |
| Camera feature/state | `features/camera/controls/tests.rs`, `preview/tests.rs`, `state/tests/camera.rs` (~11 tests incl. record survival across snapshots, stream-mode persistence) | w8 needs camera target resolution and explicit "Check camera" action tests; preview release on tab leave is untested |
| Bundled assets (`gearport-assets/src/bundled.rs`) | IHDR dimension assertion against the embedded PNG, case-insensitive driver-id lookup, materialize-once/truncated-replace | w2 needs a c310/webcam entry (pid-keyed) with a resolution test; current lookup is by driver id only |
| Locales | `gearport-ui/tests/catalog_parity.rs::locale_files_have_the_same_keys` - key set AND order vs `en.toml`, plus every `SUPPORTED` code covered (23 catalogs listed + `en`) | w6 must add `[g710]` and `[camera]` keys in identical positions in all 24 files; parity test catches misses automatically |
| Desktop i18n wiring | `cargo test -p gearport-desktop i18n` (key-resolution end-to-end; `services/i18n.rs` tests) | Runs only on macOS CI - Linux/Windows CI skips the whole desktop crate |
| IPC wire | `gearport-ipc/tests/wire_format.rs` goldens (request variant order, config reload, etc.) | Only if w3's persisted settings cross the wire (see risk 2 below) |
| ast-grep guards | Per-crate ownership rules incl. `camera-handed-to-auto-owner.yml`, `camera-whole-fps-owner.yml`, agent keyboard-write owner | w1 must keep camera-handoff and preview-explicitness guards passing; w5 consolidation may need a new "usage catalog owner" rule |

## Tests each stream must add (minimum bar)

- **w1**: a runtime-level test that app start schedules exactly one
  `enumerate_cameras()` background task (injectable counter or seam in
  `runtime.rs`), that clicking Find cameras while startup enumeration is in
  flight does not spawn a second, that no timer re-fires after completion, and
  that no preview/capture opens without user action. The last point is the
  regression guard for the Kaspersky/explicit-action rule.
- **w2**: resolution test for the webcam asset keyed by USB pid `081b`
  (bundled fallback found when no downloaded art exists), plus the existing IHDR
  dimension pattern applied to `c310.png`. G710 fit adjustment needs at most a
  rendering-fit assertion if the card geometry logic is testable; otherwise note
  it as visual-only in the PR.
- **w3**: defaults produce F1..F6 targets per layer; selecting a layer sends
  `G710Request::Profile { layer, confirm: true }` (assert payload, via the same
  Command-capture pattern `panel.rs` tests already use); assignment edits persist
  and a fresh `AppState`/config reload restores them; `m_keys_lit` status flips
  the displayed active layer. If the persisted struct rides `SavedConfig` over
  IPC, regenerate wire goldens and follow the append-only rules in
  `crates/gearport-ipc/AGENTS.md`.
- **w4**: assignment state machine (select G-key -> pick command -> target shown
  on the key row), Apply payload equals the six usages of the active layer in
  G1.. order, every debug selector named in the contract resolves in a
  `TestAppContext` render, and the two-column layout renders without panic at
  the compact size (bounds assertion where feasible; pixel-perfect layout is not
  testable and should be verified by eye per the testing skill).
- **w5**: catalog completeness (F1..F12 usages `0x3a..0x45`, A-Z `0x04..0x1d`,
  digits, named nav keys, and any media usages the crate docs bless), label to
  usage roundtrip, and rejection of any usage outside the catalog with a clear
  error - existing `validated_remap_table` tests must keep passing unchanged.
- **w6**: no new test needed; `cargo test -p gearport-ui locale` is the gate.
  New keys must land at the same position in every catalog (parity test enforces
  order, not just presence).
- **w7**: card click opens Device tab with the G710 panel visible at default
  window size - a GPUI render/selectability test if the harness allows,
  otherwise documented as manual verification.
- **w8**: camera record resolved from enumeration feeds the detail target;
  "Check camera" is the only path that opens preview (assert preview start count
  is zero before the action); preview released when leaving the tab.

## Gate matrix for wave70 (which stream triggers which CI job)

From `.agents/rules/ci.md` "If you changed X, run Y", applied to the wave70 diff:

| Change | Mandatory gate |
|---|---|
| Any Rust (all streams) | Local gate tier for the affected package set; pre-push hook runs full-workspace clippy + non-GUI rustdoc regardless |
| `gearport-ui/locales/**` (w6) | `cargo test -p gearport-ui locale`; `cargo test -p gearport-desktop i18n` when wiring/resolution changed (macOS CI only) |
| `gearport-ipc` or wire types (w3, if settings cross the wire) | Regenerate goldens, `cargo test -p gearport-ipc --test wire_format`, PROTOCOL_VERSION policy per release rules |
| `gearport-core/**` (w3, if settings struct lands there) | `wasm` job (core must build with no OS under it); MSRV awareness |
| `Cargo.toml` / new deps (w2 if any) | `cargo-deny`; publish closure only if publish flags/path deps change |
| `.ast-grep/**` or new consolidation guards | Full `ast-grep scan` + owner/prohibited-copy/path checks per the guard workflow |
| `#[cfg(target_os)]` blocks (any stream touching Windows-port paths) | `clippy-windows` proxy + hand-audit; macOS-green proves nothing |

Standing caution specific to this wave: the Linux and Windows `tests` jobs both
exclude `gearport-desktop`. Every desktop test listed above therefore runs only
on the macOS CI leg and on developer hosts. Before beta.4, run at minimum
`cargo test -p gearport-desktop g710`, `-p gearport-desktop camera`, and
`-p gearport-desktop i18n` locally on each supported host and name the results
in the release notes; on this Windows checkout cargo goes through
`./cargo-msvc.cmd`.

## Cross-stream risks to resolve before merge

1. **Usage-table ownership.** `gearport-desktop/src/state/g710.rs:24-34` mirrors
   `gearport-legacy`'s audited `FUNCTION_KEY_USAGES` as a separate const array,
   and desktop does not depend on `gearport-legacy` (only agent-core, cli, qa
   do). w5's `gkey_commands()` catalog is the natural single owner; the desktop
   copy should consume it (or gain an ast-grep guard naming the owner) instead of
   becoming a third list when w4 wires assignments. Decide this during w5 review
   (w11 territory), not silently in w4.
2. **Wire exposure of persisted G710 profiles.** If w3 stores `g710_profiles` in
   a struct that reaches `SavedConfig`/`reload_saved_config`, the wire goldens
   change. Prefer keeping the persistence inside desktop's own config surface if
   the architecture allows; if not, treat it as a wire change with full protocol
   discipline. This is the main w12 review question.
3. **Startup enumeration vs the explicit-action rule.** Waves 63/66/67 reviewed
   camera access as deliberately explicit (Kaspersky prompts once on first real
   access). Metadata-only `enumerate_cameras()` at startup is a policy change:
   the tests in w1 must prove metadata-only (no frame open, no permission
   prompt path entered), and the PR should cite the prior review decisions so the
   change reads as deliberate rather than a regression of those audits.
4. **Locale key drift.** The contract adds keys to sections that already exist
   (`[g710]`, `[camera]`); placement must match across all 24 files or the
   parity test fails on order. One writer owns this (w6) - other streams must
   not touch locales even if they invent keys first.

## Checklist before beta.4

Executed-order suggestion (full tier once the wave branches merge to beta):

1. Merge order matters: w6 (locales) and w5 (catalog) first, since w3/w4 depend
   on their contracts; then w1, w2, w7, w8; w4 last (it consumes everything).
2. `cargo fmt --all -- --check`; `RUSTFLAGS="-D warnings"` full-tier clippy and
   tests per `.agents/rules/ci.md` (rebase across many branches triggers the
   full tier, not the affected-package tier).
3. `cargo xtask ci` on a host that can reproduce the jobs; name skipped jobs
   (Linux clippy, macOS clippy, wasm, MSRV) honestly if not run locally.
4. `ast-grep scan` (and `ast-grep scan .github` if workflows changed) - expect
   the camera guards and any new catalog-owner guard to pass.
5. `cargo test -p gearport-ipc --test wire_format` if any wire type moved.
6. Desktop-specific local runs on every host (see gate matrix caution).
7. Manual smoke with the mock agent
   (`gearport-agent-mock`): launch shows the camera card appearing without a
   click (w1), G710 panel two-column layout intact at 1456x859, layer switch,
   assign + Apply roundtrip, rollback still offered.
8. Version/release hygiene: no hand-created tags, no CHANGELOG edits outside
   release-plz, `release-plz.toml` untouched.

## Not run / unresolved

- No tests or builds were executed for this review (read-only); all statements
  come from reading the tree at `7a146a2c`.
- Whether `m_keys_lit` semantics distinguish MR from M1-M3 for active-layer sync
  (w3) needs confirmation against `docs/specs/g710-protocol.md` during w3 review.
- Which media usages (PlayPause/Next/Prev/Mute/VolUp/VolDn) the G710 firmware
  actually accepts is an hardware-risk question owned by w11; w5 should ship the
  catalog behind that verdict, not ahead of it.