# Wave 64 review - i18n (w14)

Scope: the 24 locale files in `crates/gearport-ui/locales/` after the wave63
locale additions. Focus: the six G710 keys added by f8a2354b (`profile_m1`,
`profile_m2`, `profile_m3`, `onboard_note`, `gkeys_note`, `winlock_note`),
placeholder parity, and the catalog test. Whole-catalog structural checks ran
as supporting evidence. Tree at 770c33f1, worktree `wave64/w14`. Reviewer
stream: report only, no source edits.

Method: TOML parse of all 24 files (all parse cleanly); per-table key-set, key
order and `%{name}` placeholder diff against `en.toml` mirroring
`crates/gearport-ui/tests/catalog_parity.rs` semantics; flattened key-path
drift and placeholder comparison over the full catalogs (1279 entries per
file); exact-match-with-English detector for the six new keys; manual read of
ru plus spot checks of uk, de, tr, ja, zh-CN, zh-HK, zh-TW, ko; repository
parity test executed through `./cargo-msvc.cmd`.

## Findings

### P0

No gaps found. Every catalog parses, and the repository parity test is green
at this head:

- `./cargo-msvc.cmd test -p gearport-ui locale_files_have_the_same_keys`:
  `test locale_files_have_the_same_keys ... ok`, 1 passed, 0 failed. The test
  covers key set, key order and `%{name}` placeholder equality for all 23
  non-English catalogs against `en.toml`, plus the `SUPPORTED` coverage
  assertion (`crates/gearport-ui/tests/catalog_parity.rs:62-71`).
- Independent script diff agrees: no missing keys, no extras, no order drift,
  no placeholder mismatch in any of the 24 files, locally (within `[g710]`)
  and globally (flattened paths).

### P1

No gaps found in the wave63 addition itself:

- All six new keys exist in all 24 catalogs at the same positions right after
  `issue_write` (`crates/gearport-ui/locales/en.toml:1315-1320`; order
  verified identical in every file, all catalogs stay line-aligned at 1338
  lines each).
- The translations are real, not English pasted in. ru is fully Russian
  (`crates/gearport-ui/locales/ru.toml:1318-1320`, e.g. `onboard_note` =
  "У G710+ нет встроенной памяти для макросов: ..."). Spot checks of uk, de,
  tr, ja, zh-CN, zh-HK, zh-TW, ko all show native-language values.
- The only values equal to English among the six are `profile_m1`/`profile_m2`/
  `profile_m3` = "M1"/"M2"/"M3" in every locale, which are device layer
  identifiers, deliberately untranslated; consistent with the Crowdin
  `import_eq_suggestions` off policy in `.agents/rules/i18n.md`.
- No placeholder tokens occur in any of the 21 `[g710]` values in any locale,
  and the global scan found zero `%{...}` mismatches elsewhere, so the new
  copy cannot break interpolation.
- All six keys are consumed by code: buttons at
  `crates/gearport-desktop/src/features/g710/panel.rs:210-212`, notes at
  `crates/gearport-desktop/src/features/g710/panel.rs:305`,
  `:312`, `:319`. This closes the merge-ordering risk flagged in
  `docs/reports/wave63-review-i18n.md` P1-1: catalogs and call sites are both
  present at head.
- Neither wave63 locale commit (f8a2354b, 0a665c39) introduced any typographic
  dash into the catalogs (zero added lines contain U+2013/U+2014).

### P2

One observation, pre-existing, not caused by wave63:

1. Fifteen pre-existing `[g710]` strings (`en.toml:1300-1314`: refresh,
   backup, rollback, brightness, brightness_down/up, led_on/off,
   game_mode_on/off, the five issue_* messages) are byte-identical to English
   in every locale except ru, whose `ru.toml:1300-1314` is fully Russian. The
   table predates f8a2354b (last touched by rebrand commit 312c1c70), so this
   is not a wave63 regression, and `.agents/rules/i18n.md` explicitly allows
   temporary English-matching values pending Crowdin. Still worth tracking:
   `english_fill_in_report.py` will count ~15 fill-ins per locale for this
   table, and until Crowdin delivers, ru is the only complete G710 panel
   translation. Suggested follow-up outside this stream: let Crowdin run for
   the `[g710]` table or accept the fill-in state knowingly.

## Verification commands

- `python` audit script (scratch, not committed): parse + parity + paste
  detection over all 24 files. Result: structural checks clean; only artifact
  was the intentional M1-M3 equality.
- `./cargo-msvc.cmd test -p gearport-ui locale_files_have_the_same_keys`:
  PASS (see P0).