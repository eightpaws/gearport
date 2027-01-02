# Wave 63 review w16: release/docs consistency (0.1.2)

Scope: Cargo versions, CHANGELOG 0.1.2, README, README-GEARPORT, docs covering
auto_install_updates / updates / G710, and v0.1.2 release-note claims vs code.
Reviewed at HEAD 6b3e5048 (branch wave63/w16, identical to develop base).
Read-only review; no source files modified.

## P1

### P1-1. Docs advertise a `Later` button that does not exist at this head

- docs/USAGE.md:19-20 lists update-dialog buttons `Check` / `Download & Install`
  / `Later` / `Restart`; docs/help/user-guide-0.1.md:237-240 repeats it
  (`Later` - позже).
- Code at HEAD renders only three contextual actions:
  crates/gearport-desktop/src/windows/settings/updates.rs:122-137
  (`update-install`, `update-restart`, `update-check`). Grep for
  `updates.later` / `update-later` across crates/gearport-desktop and
  crates/gearport-ui sources: no hits.
- The locale key exists but is orphaned: crates/gearport-ui/locales/en.toml:654
  (`later = "Later"`), zero consumers.
- Meanwhile CHANGELOG.md:8-9 and README-GEARPORT.md:10-12 list only
  `Check / Download & Install / Restart`, so the docs disagree with each other
  today.

Wave63 w1/w2 are implementing the Later button in flight, which will close the
gap for USAGE/user-guide; README-GEARPORT and CHANGELOG would then need the
same wording. Until those branches merge, shipped docs describe a control the
shipped binary does not have. Verify resolution before the next tag.

### P1-2. `check_for_updates` default is contradicted by its own comments, docs and example config

Actual default is ON:

- crates/gearport-core/src/config/settings.rs:180-181
  (`#[serde(default = "default_true")] pub check_for_updates: bool`) and
  settings.rs:503 (`check_for_updates: true` in `Default`).

Contradicting statements:

- crates/gearport-desktop/src/runtime.rs:111-112: comment says the first-launch
  prompt exists "since it defaults to off", while the guard at runtime.rs:113-115
  only opens the consent window when `check_for_updates` is already false - for
  a fresh install (default true) the prompt can never appear, so the stated
  rationale is wrong.
- crates/gearport-core/src/config/settings.rs:192-195: `update_prompt_seen` doc
  calls the hidden default "a privacy-conscious default of
  `check_for_updates = false`" - directly opposite to the field's own default.
- docs/config.example.toml:7 ships `check_for_updates = false` as the example
  value with no note that this deviates from the real default.
- docs/reports/msi-autoupdate-status.md:13 still says both switches are
  "по умолчанию выключены" (historical status doc; w8 owns its refresh).

Behavior itself is benign (offer-only checks, nothing downloads), but the
privacy/story around the default is told three different ways. One owner should
fix the comments and the example together; decide whether the example intends
to model a default or an opt-out.

## P2

### P2-1. Stale `schema_version = 11` references vs code value 12

Code and example are consistent at 12:
crates/gearport-core/src/config.rs:143 (`SCHEMA_VERSION: u32 = 12`),
crates/gearport-migrate/src/convert.rs:32 (`CONVERT_SCHEMA_VERSION = 12`),
docs/config.example.toml:2.

Stale docs:

- docs/CONFIGURATION.md:62: "schema_version is required and currently `11`".
  Owned by w8 (its brief includes "schema version 12") - confirm the fix lands.
- docs/GEARPORT-CODE-MAP.md:175, :379, :392: three occurrences of
  `schema_version = 11`. This file is NOT in any wave63 stream's allowed-file
  list; as things stand nobody is assigned to correct it.

### P2-2. xtask pins gearport-core to 0.1.0 while USAGE claims all local deps are 0.1.2

- xtask/Cargo.toml:35: `gearport-core = { version = "0.1.0", path = ... }`.
- docs/USAGE.md:23 claims "Версия 0.1.2 в Cargo.toml (включая локальные
  зависимости)".

Path dependencies resolve locally so builds are unaffected (all member crates
are 0.1.2 via `version.workspace = true`, except vendored gearport-async-hid
which hardcodes a matching 0.1.2), and Cargo.lock shows every gearport-* at
0.1.2. Cosmetic drift, but the USAGE sentence is not strictly true. Either bump
the pin or soften the claim.

### P2-3. User guide overstates the tray on Windows

docs/help/user-guide-0.1.md:237 says the app shows the available version and
buttons "В Settings -> Updates (и в трее)", and :279 repeats "трей и
Settings -> Updates". On Windows the agent tray menu is deliberately minimal:
crates/gearport-agent/src/tray_windows.rs:8-11 documents "Show Main Window" and
"Quit" only (no deeplink scheme registered), so no update surface exists in the
Windows tray. macOS routes Check-for-Updates through a deeplink
(app/menu.rs:168-185 is the GUI side). Scope the sentence to the Updates page
or mark the tray part macOS-specific.

### P2-4. CHANGELOG.md format has drifted from the generator that owns it

Root AGENTS.md and release-plz.toml state the root CHANGELOG is written by
git-cliff via `.config/cliff.toml` + `cargo xtask release changelog`
(.github/workflows/release-plz.yml:115-118). But:

- CHANGELOG.md:3 uses a hand-written heading `## Gearport 0.1.2 - 2026-12-30`
  instead of the cliff body template `## [x.y.z] - date` (.config/cliff.toml
  body block).
- xtask/src/commands/release/changelog.rs `strip_version_section` looks for
  `## [{version}]` headings, which never match the current file, so the
  idempotent-strip path silently does nothing for hand-written history.
- No `[Unreleased]` section exists although cliff.toml's header template emits
  one.

Not urgent (next release simply prepends a differently shaped section), but the
two changelog voices will keep diverging until someone picks one owner for real.

### P2-5. Manual tagging vs the "release-plz owns tags" rule

AGENTS.md (Releases) says only release-plz creates stable `v{version}` tags and
hand-created tags are forbidden. In practice this fork publishes through
scripts/publish-release.cmd, which creates the annotated tag itself
(scripts/publish-release.cmd:100-141, reading VERSION from root Cargo.toml), and
tag v0.1.2 is a manual annotated tag by Anton pointing at 3971328d (two commits
behind HEAD; the trailing README rewrite landed post-tag, docs-only). The fork
docs (user-guide section 7, msi-autoupdate-status.md) describe exactly this
flow, so it is deliberate - but root guidance and fork practice contradict, and
a future agent following AGENTS.md literally would refuse to cut a release.
Worth one clarifying line in AGENTS.md or DEVELOPMENT.md.

### P2-6. docs/reports/msi-autoupdate-status.md is outdated (known, w8-owned)

Confirmed still stale at HEAD: describes the 0.1.0 state (switches off by
default, "не сделано: релиз не создан" sections) while v0.1.0/v0.1.2 releases
were published afterwards (see the appended status blocks and live tags).
w8's brief already includes refreshing this file; listed here only so the wave
report accounts for it.

## Verified clean - no gaps found

- Version uniformity: workspace `version = "0.1.2"` (root Cargo.toml:49); all
  members inherit it; Cargo.lock has no gearport-* below 0.1.2; MSI artifact
  name pattern `gearport-<version>-windows-x86_64.msi` is identical in
  package-msi.cmd:28, publish-release.cmd:104, README.md:60 and WXS version
  plumbing; tag v0.1.2 exists and matches the version in-tree.
- Offer-only story is told consistently by updater.rs module docs
  (platform/updater.rs:18-38, incl. the explicit "auto_install_updates is a
  legacy field with no effect" note), CHANGELOG.md:8-14, README.md:30,39,
  README-GEARPORT.md:10-13 and USAGE.md:18-22 (minus the Later clause of
  P1-1). Legacy key handling matches docs: settings.rs:186-191
  (skip_serializing + discarding deserializer) with the dedicated test at
  settings.rs:1218-1223.
- G710 claims in CHANGELOG.md:18-19,24-25 check out against code: driver
  `g710-legacy` / PID 0xc24d registered (gearport-device-registry/src/g710.rs:26-28),
  M-layer nibble bits M1..M3 = 0x01/0x02/0x04 with the fourth bit documented
  as M-R, not M4 (gearport-legacy/src/control.rs:607-625), rollback button uses
  `tr!("g710.rollback")` (features/g710/panel.rs:222-223) and the key exists
  (locales/en.toml:1302 area), tray row for a G710 snapshot is covered by
  tests (gearport-agent/src/tray_model/tests.rs:438-477). Deep end-to-end
  validation belongs to w9/w6, not this review.
- Release-script renaming claim (CHANGELOG.md:20-21): gate-0.1.2.cmd,
  acceptance-0.1.2.ps1, check-wxs-0.1.2.ps1 all exist; no stale 0.1.0/0.1.1
  script-name references remain in scripts/ or .github/.
- Camera story (background scan removed, explicit action only, Kaspersky note)
  is consistent across README.md:28, CHANGELOG.md:15-17,26-27, USAGE.md:33-37
  and user-guide-0.1.md:291-292; runtime startup performs no camera scan
  (runtime.rs camera wiring is empty-list at boot). Full handle/lifetime audit
  is w11's scope.
- README links resolve: docs/USAGE.md, docs/help/user-guide-0.1.md,
  docs/DEVELOPMENT.md, CHANGELOG.md, NOTICE, LICENSE-MIT, LICENSE-APACHE all
  exist; scripts cited by README (build-release.cmd, package-msi.cmd,
  cargo-msvc.cmd wrapper convention) are present.
- SHA256SUMS-based manual install path documented identically in user-guide
  section 7 (steps 1,3) and package-msi.cmd:55 (checksum generation).

## Summary

No P0. Two P1s: docs shipping a phantom `Later` button (closes when wave63
w1/w2 merge; README-GEARPORT/CHANGELOG wording must follow) and a three-way
contradiction over the `check_for_updates` default. Six P2s, the most actionable
being the unowned stale schema references in docs/GEARPORT-CODE-MAP.md and the
AGENTS.md-vs-fork-practice tagging contradiction. Everything else in the
release/docs surface verified consistent with code at 6b3e5048.