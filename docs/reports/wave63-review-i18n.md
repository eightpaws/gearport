# Wave 63 review - i18n (w12)

Scope: every `tr!`/`t!` key used in the workspace vs `crates/gearport-ui/locales/en.toml`,
parity across all 24 locale catalogs, interpolation argument correctness, and dead
catalog entries. Base and review tree both at `6b3e5048` (worktree `wave63/w12`).

Method: static scan of all tracked `*.rs` for `tr!`/`t!`/`rust_i18n::t!` with literal
keys (1389 call sites, 1044 distinct keys), TOML flatten + set/order/placeholder diff
of all 24 catalogs, name-arg-vs-placeholder comparison for all 190 interpolated call
sites, plus the repository's own parity test.

## Findings

### P0

No gaps found. Every statically used locale key resolves in `en.toml`:

- 0 keys used by code are missing from `en.toml` (scan over all crates, examples
  and tests included).
- Interpolated calls: all 190 `tr!(key, name => value)` sites pass exactly the
  `%{name}` placeholders declared in the English value. One scanner hit
  (`crates/gearport-desktop/src/features/named_profiles.rs:258`) is a `format!`
  false positive, not a `tr!` mismatch.
- Catalog hygiene: no duplicate keys in any of the 24 files; every placeholder in
  every catalog uses the `%{name}` form (0 legacy `{name}` forms).

### P1

1. Wave 63 contract keys are not in any catalog yet (expected sequencing risk).
   At head, `g710.profile_m1`, `g710.profile_m2`, `g710.profile_m3`,
   `g710.onboard_note`, `g710.gkeys_note`, `g710.winlock_note` are absent from
   all 24 locales (`crates/gearport-ui/locales/en.toml` `[g710]` table ends at
   line 1314 with `issue_write`; no `profile_m*`/`*_note` keys anywhere).
   These are owned by stream w4 and have not landed. Any stream that merges a
   `tr!("g710.profile_m1")` call site (w3) before w4's catalog change ships will
   render the raw key string in the UI, because rust-i18n falls back to the key
   text and the parity test only compares catalogs against each other, not
   against call sites. Merge order must be: w4 first, then w3/w1/w2 consumers.
   Not a defect at this head; flagged as a coordination gate.

2. `updates.later` exists in all 24 `[updates]` sections but has zero use sites
   at head. That is by design (stream w1 owns the Later button); listed here so
   nobody "cleans it up" as dead before w1 lands. Evidence: key present in
   `crates/gearport-ui/locales/en.toml` `[updates]`; `git grep '"updates.later"'`
   over `*.rs` returns nothing.

### P2

Dead catalog entries: 33 keys defined in `en.toml` (and mirrored in all 23 other
locales) that no `.rs` file references, neither as a literal nor via any observed
dynamic assembly (the only `format!("{prefix}.{var}")` pattern in the workspace is
agent state naming in `crates/gearport-agent-core/src/observable.rs:517`, not
i18n):

    about.about_summary
    about.licensed_under_mit_or_apache_2_0
    about.releases
    action_ring.application_path_or_url
    action_ring.haptic_sense_panel
    action_ring.open_application
    action_ring.show_actions_ring
    actions.gesture_named
    actions.gestures
    actions.turn_off_gestures
    actions.unbound
    app.open_gearport
    camera.camera_controls
    common.middle
    device.active_device
    device.slot
    g710.brightness_down
    g710.brightness_up
    import_wizard.plan_assignments
    import_wizard.plan_unmapped
    keyboard.retry
    pairing.pairing_mode_description
    pairing.search_for_devices
    permissions.accessibility_granted
    profiles.add_app_dialog
    profiles.app_profile_scope_description
    profiles.no_recent_applications
    profiles.open_an_app_to_add_it_here
    profiles.remove_app_profile_multiple_overrides
    profiles.remove_app_profile_single_override
    profiles.remove_profile_description
    profiles.remove_this_app_profile
    updates.later   (reserved for w1, see P1 item 2 - do not remove)

Excluding `updates.later`, that leaves 32 removal candidates. Each removal would
have to touch all 24 files at the same position (parity test enforces order), so
this is cleanup backlog, not urgency. Some may be intentionally kept for upcoming
copy (several read like finished sentences awaiting their widget); recommend the
maintainer prune deliberately rather than mechanically.

## Verified clean (no gaps found)

- Cross-catalog parity: all 23 non-English catalogs carry exactly the `en.toml`
  key set, in the same order, with identical `%{...}` placeholder sets per key.
  Confirmed both by independent TOML diff and by the repository test:
  `./cargo-msvc.cmd test -p gearport-ui locale_files_have_the_same_keys` ->
  `test locale_files_have_the_same_keys ... ok` (1 passed, 0 failed).
- Coverage guard: `crates/gearport-ui/tests/catalog_parity.rs:62-71` asserts the
  hand-written `include_str!` list equals `gearport-core`'s `SUPPORTED` list, so
  a new locale cannot ship unchecked; the assertion passes (24 locales).
- Placeholder syntax: uniform `%{name}` style across all catalogs; no stray
  `{name}` that rust-i18n would not interpolate.
- Dynamic key paths (`translation_key()` in `crates/gearport-core/src/binding/`
  and overlay `rust_i18n::t!(key)`) resolve through literals embedded in the same
  source files, which the literal scan covers; no unresolved dynamic
  constructions were found.