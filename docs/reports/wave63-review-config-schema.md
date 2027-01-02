# wave63 w13 review: config schema 12, migration/convert paths, settings docs, legacy keys

Reviewer: w13. Base compared against D:/work/gearport (develop @ 6b3e5048), worktree
branch wave63/w13 at the same head. Source read-only; findings below with file:line evidence.

## Scope verified

- Owner constant: `SCHEMA_VERSION: u32 = 12` at crates/gearport-core/src/config.rs:143,
  with the v12 contract documented at config.rs:74-78 (legacy `auto_install_updates`
  accepted, value discarded, never written back). No gaps found.
- Load path: crates/gearport-core/src/config/file.rs `parse_config` (file.rs:311-352):
  header parsed first, version 0 or > 12 rejected with `UnsupportedSchemaVersion`
  (file.rs:316-321), obsolete-field gate (file.rs:354-381) for `button_bindings`,
  `gesture_bindings`, `gesture_owner` with per-field last-version rules, migration
  passes gated at <= 3 / <= 4 / <= 6, duplicate-route repair, undefined-app-alias
  rejection, and the loaded config re-stamped to the current version (file.rs:350).
  Pre-migration copies kept as `<name>.toml.v<N>.bak` (file.rs:469-484) and only
  cleared after a successful atomic save (file.rs:233-266). No gaps found.
- Convert mirror: `CONVERT_SCHEMA_VERSION: u32 = 12` at
  crates/gearport-migrate/src/convert.rs:32, deliberately mirrored because
  gearport-migrate does not depend on gearport-core. The sync guard lives in
  crates/gearport-cli/src/cmd/migrate.rs:2105-2111
  (`convert_schema_version_mirrors_gearport_core_owner`) and compares both constants
  directly. Test run: `./cargo-msvc.cmd test -p gearport-cli convert` -> 17 passed,
  0 failed, including the guard and `convert_end_to_end_writes_valid_toml_to_out`
  which asserts `schema_version = 12` in the emitted TOML. No gaps found.
- Legacy key handling: crates/gearport-core/src/config/settings.rs:186-191 keeps
  `auto_install_updates` under `deny_unknown_fields` with
  `deserialize_with = "deserialize_ignored_auto_install"` and `skip_serializing`;
  the deserializer discards any value (settings.rs:854-862); default is false and
  the key is never persisted (settings.rs:501-506). Test run:
  `./cargo-msvc.cmd test -p gearport-core legacy_auto_install_updates_is_ignored_and_not_persisted`
  -> 1 passed. Test fixtures that still write `schema_version = 11`
  (config/tests/per_app.rs:542, agent-core orchestrator tests/saved_settings.rs:176)
  use it correctly as legacy input that must load, not as a claim about the current
  version. No gaps found.
- Example config: docs/config.example.toml:2 declares `schema_version = 12`. Consistent.

## Findings

### P1

1. docs/CONFIGURATION.md:62 states "`schema_version` is required and currently
   `11`". The owner constant is 12 (crates/gearport-core/src/config.rs:143). The
   surrounding version-history block (docs/CONFIGURATION.md:47-59) also stops at v11
   and does not mention the v12 rule that matters most to users hand-editing the
   file: `auto_install_updates` loads from old files, is ignored, and disappears on
   save. Note: docs/CONFIGURATION.md is in w8's allowed set, so the fix belongs to
   w8's docs pass; reported here as a consistency defect, not edited by w13.

### P2

2. Stale "schema 11" claims outside w8's file list, informational only:
   - docs/GEARPORT-CODE-MAP.md:392 describes the current config crate table with
     `schema_version = 11` (present-tense claim, not a historical entry); the other
     mentions at :143 and :379 describe wave-13-era output and read as history.
   - docs/specs/ui-inspector-plan.md:206 mentions `schema_version = 11` for the
     convert preview; a plan document, so staleness is expected, but it could mislead
   anyone copying from it.
   Neither file is assigned to a writer stream in tasks.md; flagging for the
   maintainer rather than editing.

## Unresolved

- None blocking. Finding 1 needs a one-line doc fix owned by w8; finding 2 is
  optional cleanup.

## Commands actually run

- `./cargo-msvc.cmd test -p gearport-cli convert` -> 17 passed, 0 failed
- `./cargo-msvc.cmd test -p gearport-core legacy_auto_install_updates_is_ignored_and_not_persisted` -> 1 passed