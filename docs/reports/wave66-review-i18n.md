# Wave 66 review w14 - G710 i18n state (locales)

Stream w14, reviewer role. Read-only on source; this report is the only artifact.
Base head: `ce45ba3b` (worktree `D:/work/gearport-wt/w14`, branch `wave66/w14`), version 0.1.2.
Scope per tasks.md: "[g710] English fill-in in 23 locales, list table state, placeholder parity (after base head)".

## Method and evidence

- Offline parse of all 24 catalogs under `crates/gearport-ui/locales/*.toml` (section `[g710]`,
  key set, key order, value-for-value comparison against `en.toml`, placeholder-token scan).
- Authoritative guard run: `./cargo-msvc.cmd test -p gearport-ui locale_files_have_the_same_keys`
  -> `test locale_files_have_the_same_keys ... ok`, 1 passed, 0 failed (exit 0).
  This test enforces exact key set, key order, and interpolation-placeholder parity
  (`.agents/rules/i18n.md:35-38`), so its pass certifies structural parity for all 24 files.

## Table state

All 24 catalogs share one uniform `[g710]` layout: section header at line 1269 in every file,
19 keys at lines 1270-1288, identical key order, no duplicate keys, no extra or missing keys
anywhere. `[g710]` sits between the preceding device section and `[vendor_guard]` in every file.

The 19 keys at base head (`en.toml:1270-1288`):

| # | Key | EN value (en.toml) | Referenced in code? |
|---|-----|--------------------|---------------------|
| 1 | refresh | Refresh | yes - panel.rs:251 |
| 2 | backup | Backup | yes - panel.rs:257 |
| 3 | rollback | Rollback | no call site (dormant, see below) |
| 4 | brightness | Brightness | yes - panel.rs:267 |
| 5 | led_on | on | yes - panel.rs:189 |
| 6 | led_off | off | yes - panel.rs:189 |
| 7 | game_mode_on | Enable game mode | yes - panel.rs:202 |
| 8 | game_mode_off | Disable game mode | yes - panel.rs:202 |
| 9 | issue_confirmation_required | Confirmation required | yes - state/g710.rs:125 (label_key) |
| 10 | issue_unsupported | Not supported on this host | yes - state/g710.rs:126 |
| 11 | issue_device | Device unavailable | yes - state/g710.rs:127 |
| 12 | issue_encoding | Encoding error | yes - state/g710.rs:128 |
| 13 | issue_write | Write refused | yes - state/g710.rs:129 |
| 14 | profile_m1 | M1 | yes - panel.rs:212 |
| 15 | profile_m2 | M2 | yes - panel.rs:213 |
| 16 | profile_m3 | M3 | yes - panel.rs:214 |
| 17 | onboard_note | The G710+ has no onboard macro memory... | yes - panel.rs:304 |
| 18 | gkeys_note | G-keys support mirroring to the number row... | yes - panel.rs:311 |
| 19 | winlock_note | Win-lock is not handled by Gearport yet... | yes - panel.rs:318 |

Keys 14-16 (`M1`/`M2`/`M3`) are hardware layer names; identical-to-English values there are
correct in every locale, including ru.

Key 3 (`rollback`) has no `tr!` reference at base head: the panel comment at
`crates/gearport-desktop/src/features/g710/panel.rs:244` documents that the duplicate
Rollback button was removed because no rollback request exists over IPC yet (wave63 w9 P1-1).
Intentional dormant key awaiting w1's restoration of the button - not a defect.

## English fill-in state (the w14 ask)

Result of the value-for-value scan, identical across all 23 non-English locales:

- Translated in every locale (3): `onboard_note`, `gkeys_note`, `winlock_note`.
  Spot-checked de, fr, ru, zh-CN: faithful to the current English meaning, no mistranslation.
- Left as English fill-in in all 23 non-English locales (13 translatable words):
  `refresh`, `backup`, `brightness`, `led_on`, `led_off`, `game_mode_on`, `game_mode_off`,
  `issue_confirmation_required`, `issue_unsupported`, `issue_device`, `issue_encoding`,
  `issue_write`, and `rollback` (unreferenced anyway).
- Language-neutral (3): `profile_m1`, `profile_m2`, `profile_m3`.
- Exception: `ru.toml` is fully translated - all 16 translatable keys differ from English
  (e.g. `refresh = "Обновить"`, `game_mode_on = "Включить игровой режим"`).

Per .agents/rules/i18n.md:24-31, values equal to English are an allowed temporary state;
Crowdin improves them later and the merge script applies only improved values. This is a
translation backlog, recorded here as inventory for w4 (which touches these files anyway)
and for the Crowdin job summary, classified below as P2 observation, not a build defect.

## Placeholder parity

Scanned every `[g710]` value in all 24 locales for `{...}` interpolation tokens and
printf-style tokens (`%s`, `%d`, etc.): none present anywhere. Parity is trivially exact,
and the passing `locale_files_have_the_same_keys` test additionally guarantees the general
interpolation-parity invariant. No gaps found.

## Findings

P0: none.

P1: none. Structural parity, placeholders, and key wiring all pass.

P2-1 - raw catalog key rendered in user-visible text.
`crates/gearport-desktop/src/features/g710/panel.rs:337-342`: `issue_text()` formats
`issue.label_key()` directly, so a refused write shows e.g. `Refused: g710.issue_write (...)`
with the literal internal key in every locale. `G710Issue::label_key` (state/g710.rs:123-131)
is fine as an API, but the render site must resolve the localized label (a match invoking
`tr!` per variant) instead of printing the key. Owner: whoever next edits panel/state
(w1 or w6); w6's new tests can pin the rendered label.

P2-2 - hardcoded English status strings outside the catalog.
`crates/gearport-desktop/src/features/g710/panel.rs:172` ("No request sent yet."),
`:175` ("Refused by the agent."), `:178` ("Served, but the report could not be parsed."),
`:346` ("Served."): shown untranslated in all 24 locales. Suggest catalog keys under
`[g710]` when the section is next edited (same change as P2-1 keeps one touch).

P2-3 (observation, policy-allowed) - 13 `[g710]` keys sit as English fill-in in 23 locales;
only ru is fully translated. Inventory above; Crowdin backlog, tracked by
`english_fill_in_report.py` per .agents/rules/i18n.md:50-53.

## Coordination notes for wave66 streams

1. `gkey_remap` and `gkey_default` do not exist in any catalog at base head (expected:
   w4 owns their addition). Because TOML catalogs compile into the binary and `tr!` resolves
   at compile time, w3's buttons and w6's tests referencing those keys cannot compile before
   w4's locale change lands; ordering w4 first (or landing them together) is required.
2. The wave66 contract rewrites the meaning of `winlock_note` (Game mode IS the Win-lock;
   no separate software lock). Current translations faithfully express the OLD meaning, so
   w4 must rewrite all 24 values deliberately, not mechanically extend them; after the
   change Crowdin will treat all 24 EN sources as changed strings.
3. If w1 restores the Rollback button, `g710.rollback` is already present in all 24
   catalogs (still English fill-in in 23 locales) - no locale edit needed for the key itself.

## Verdict

No P0/P1 gaps. Structural state is healthy: 24/24 catalogs, identical 19-key `[g710]`
set and order, placeholder parity certified by the passing guard test. Two real P2 defects
(P2-1 key leak, P2-2 hardcoded status strings) plus the documented fill-in backlog are
listed with owners above.