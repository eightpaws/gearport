# Wave 72 / w12: review of locales and device-photo assets

Read-only review at HEAD `e046f6ff` (branch `wave72/w12`, tree clean before
this report). Scope per the wave task list: the locale catalogs and the
device-photo assets - the G710+ front-view photo, the camera (C310) photo,
the replacement of slide crops with official product photos, and whether
every owner device photo is wired. No source was modified; this report is
the only artifact.

## Verdict

No P0 and no P1. Catalog structure is healthy: all 24 locales carry exactly
`en.toml`'s 1272 keys in identical order with identical placeholders, and
both guard suites pass. Two P2 findings on the asset side (one orphaned
photo, one undocumented-provenance question carried over from wave 70) and
one P3 on locale copy drift. Two items here are already owned by wave72 w3
(SUPPORTED picker order, the stale gpui-component doc claim) and are only
cross-referenced, not re-reported.

## Method and evidence

1. Independent catalog scan with a real TOML parser (Python `tomllib`, not
   the parity test's line parser): flattened all 24 catalogs under
   `crates/gearport-ui/locales/`; compared key sequences against `en.toml`.
   Result: 0 key-set diffs, 0 order diffs, 0 placeholder-set diffs across
   all 23 non-English catalogs. Key count: 1272 per catalog.
2. `./cargo-msvc.cmd test -p gearport-ui --test catalog_parity` - 1 passed
   (`locale_files_have_the_same_keys`).
3. `./cargo-msvc.cmd test -p gearport-assets` - 25 passed, 0 failed,
   including `declared_dimensions_match_the_embedded_png_header` (the wave70
   red test is green again after `a64b499e` + `607b9837`), the USB-pid lookup
   test for `0x081b`, and the one-identity-key-per-entry guard.
4. PNG header inspection (raw bytes): `g710-plus.png` 1490x765 RGBA,
   950425 bytes; `c310.png` 652x560 palette+tRNS, 128575 bytes;
   `g502x-lightspeed.png` 1400x1210 RGBA, 653860 bytes. Declared dimensions
   in `BundledArt` match the IHDR of both embedded entries.
5. Visual inspection of all three photos: no slide frames, watermark, store
   logos, or screenshot chrome in any of them; product markings on the
   devices themselves only.
6. Reference scan: `grep` for every occurrence of each photo filename and
   for `include_bytes!`/`device-images` across all crates, xtask, packaging,
   and workflows.

## Asset findings

### P2-1: `g502x-lightspeed.png` is committed but referenced by nothing

`ec7ebdc0` added `design/device-images/g502x-lightspeed.png` (653860 bytes,
1400x1210, proper alpha channel: 73% fully transparent pixels) alongside the
other two photos, but no code consumes it:

- `crates/gearport-assets/src/bundled.rs` embeds only `g710-plus.png` and
  `c310.png`; `BUNDLED_ART` has exactly two entries (`g710-legacy` by driver
  id, `logi-c310` by USB pid `0x081b`).
- No `include_bytes!` anywhere else points at `design/device-images`
  (the only other hit is the app logo in `app_assets.rs`).
- Repo-wide grep for `g502x-lightspeed` hits only migrate/import fixtures
  and their tests - never an asset path.

So the file is dead weight in the repository today, and the question it
raises is which behavior is intended: if the registry mirror carries a depot
for G502 X models, online cards resolve through the mirror and the local
photo would matter only as an offline/fallback source - in which case it
should be wired into `BundledArt` (it has no driver id yet, so it needs the
same treatment the C310 got: a stable key plus a lookup) or explicitly
documented as mirror-source material. If nothing intends to use it, it
should be removed. Left as-is, the next reader cannot tell which story is
true, and the guard tests do not cover it (they iterate `BUNDLED_ART`, which
does not contain the entry).

### P2-2: photo provenance and license remain undocumented (carried from wave 70)

`design/LICENSE` declares the brand assets All Rights Reserved and excludes
them from MIT/Apache, but says nothing about `design/device-images/`. The
three photos are Logitech product imagery compiled into a dual-licensed
binary via `include_bytes!`; wave70's asset-pipeline review (section 4)
asked for the source URL and license terms to be pinned down, and none of
`7a146a2c`, `e36fe18c`, `ec7ebdc0`, `a64b499e`, or `607b9837` recorded them
(the last three have empty commit bodies). Decision stays with the
maintainer; the concrete gap is that no file in the repo answers "where did
these images come from and under what terms". A short
`design/device-images/README.md` (source page, retrieval date, license
statement) would close it.

### Verified good on the asset side

- G710+ front view: `607b9837` replaced the illustration with the official
  front-view photo and updated the declared dimensions to 1490x765 in the
  same commit - declaration and IHDR agree, guard test green. The panel
  renders it through the ordinary scaled-image path
  (`features/g710/panel.rs::bundled_keyboard_photo` -> `materialize` into
  the user asset cache), and the device record gets it via the driver-id
  fallback, preserving the "registry first, bundled second" order.
- Camera photo: `camera_record` calls
  `resolver.resolve(...).or_else(|| bundled_camera_fallback(product_id))`
  (`state/devices.rs:549-551`), keyed by the same 4-hex pid the registry
  indexes cameras by; negative lookup tested (`0x082d` absent). Offline and
  first-run states render the photo instead of the eye glyph.
- No slide crops remain: all three files are clean cutouts. Minor cosmetic
  note only - the G710+ cutout shows a thin white fringe along the keyboard
  contour; invisible against light card backgrounds, acceptable.
- Binary-size impact is real but bounded: the embedded pair totals ~1.05 MB
  (was ~10 KB before wave 70). Nothing exceeds reason for a settings app,
  but the wave70 suggestion of a per-entry byte ceiling in the guard test is
  still unimplemented and worth keeping on the list.

## Locale findings

### P3-1: `camera.access_note` semantics changed in en/ru only; 22 locales keep the old copy

`e046f6ff` rewrote the note's meaning ("the camera opens only via the
Check camera button; Kaspersky asks once - choose Allow now and Remember")
and added `camera.check_camera`, but only `en.toml` and `ru.toml` carry the
new note text. The other 22 catalogs still describe the previous behavior
and reference the old button name, e.g. uk:

- button label now: `Перевірити камеру` (`camera.check_camera`)
- note still says: `Доступ до камери запитується лише при натисканні
  «Перевірити»...` - a label that no longer exists on screen.

Same pattern in de ("auf Prüfen klicken" vs button "Kamera prüfen"), fr,
ja, zh-CN, ko, pl, and the rest. This does not violate the i18n contract -
keys, order, and placeholders are intact, and the rules explicitly allow
non-English values to lag until Crowdin improves them - so it is not a
build or parity problem. It is a user-visible copy mismatch between the
note and the button it explains, persisting until the next Crowdin round.
Given the string is one sentence, hand-updating the handful of active
locales (uk, de, fr, pl, ...) would be cheap; otherwise track it as known
lag. Unrelated pre-existing quality note seen during the scan: several
CJK catalogs carry machine-translation spacing artifacts (e.g. ja
"Kaspersky が 一度 きく があります"); predates this wave, no action here.

### Cross-references (owned by wave72 w3, not re-reported)

- SUPPORTED picker order vs the documented "native-name alphabetical within
  each script" rule (the `be` placement) - wave71 review finding, assigned
  to w3; still present at this head, unchanged by anything reviewed here.
- The doc claim on `SUPPORTED` about which locales gpui-component bundles -
  wave71 P2-1, assigned to w3; text at `crates/gearport-core/src/locale.rs`
  is unchanged at this head.

### Verified good on the locale side

- Full parity as measured above; the new `check_camera` key landed in all
  24 catalogs at the same position (right after `click_to_enable_camera_access`,
  matching en), so the diff-aligned ordering convention held in
  `e046f6ff` and `c3e033c4`.
- English fill-in ratios are in the normal band (highest non-en: nl 109/1272,
  lowest: zh-CN 46/1272); nothing suggests a stalled Crowdin export.
- Call-site wiring checked: `app/detail.rs:983,988` uses both
  `camera.access_note` and `camera.check_camera`; the button label and the
  note now name the same action in en and ru.

## What I checked

- Read: `gearport-assets/src/bundled.rs` (table, lookups, guards),
  `gearport-desktop/src/state/devices.rs` (`camera_record`,
  `bundled_camera_fallback`, `append_standalone`),
  `features/g710/panel.rs` (photo materialization), `app/detail.rs` (camera
  tab wiring), `gearport-core/src/locale.rs` (SUPPORTED + doc comments),
  `.agents/rules/i18n.md`, `docs/reports/wave70-review-asset-pipeline.md`,
  `docs/reports/wave71-review-locales.md`, commit bodies and stats for
  `7a146a2c`, `e36fe18c`, `ec7ebdc0`, `a64b499e`, `607b9837`, `e046f6ff`.
- Ran: `cargo test -p gearport-assets` (25 ok), `cargo test -p gearport-ui
  --test catalog_parity` (1 ok), the tomllib catalog scan, raw IHDR/alpha
  reads of all three PNGs, visual inspection of all three photos.

Unresolved outside this review's zone: wiring or removal of the orphaned
G502 X photo and the provenance note belong to whoever owns the asset
pipeline next; the access_note translation lag belongs to the i18n/Crowdin
cycle.