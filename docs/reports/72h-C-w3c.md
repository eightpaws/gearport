# Отчёт WP5 (72h-C-w3c): записи G710+, фикстура `g710-001`, replay-тест

Дата: 28.12.2026. Ветка: `wave6/w3`, worktree `D:\work\gearport-wt\w3`.

Зона: `crates/gearport-legacy/**`, `fixtures/**`, этот отчёт.

## Что сделано

### 1. Разбор записей G710+ (`crates/gearport-legacy/src/record.rs`)

Новый модуль-оболочка поверх уже существующих payload-декодеров:

- `G710Record` - `KeyEvent(Report3)` (report 3), `Leds(LedBits)` (feature 6),
  `Backlight(u8)` (feature 8), `GKeyMapping(Vec<GKeyMapping>)` /
  `MirrorDisabled` (feature 9), `GameMode(GameModeState)` (report `0x0305`);
- `decode_record(id, payload)` - диспетчер по id отчёта/фичи; неизвестный id -
  `LegacyError::UnknownCode { context: "G710 report id", .. }`, пустой
  payload feature 8 - `BadLength`;
- `decode_report(&[u8])` - то же, когда id идёт первым байтом отчёта;
- константы `REPORT_ID_KEY_EVENTS = 3`, `REPORT_ID_GAME_MODE = 5`,
  `FEATURE_ID_LEDS = 6`, `FEATURE_ID_BACKLIGHT = 8`,
  `FEATURE_ID_GKEY_MAPPING = 9`;
- `DEFAULT_BRIGHTNESS` теперь реэкспортируется из `lib.rs` (нужен тесту кэша).

Как и остальные декодеры крейта, это read-only разбор байтов без HID-хендла
и без зависимостей (новых зависимостей нет, `Cargo.lock` не тронут).
Раскладки по-прежнему `[гипотеза]` до USBPcap-захвата
(`docs/specs/g710-hidpp10-ids.md` § 5).

### 2. Синтетическая фикстура `fixtures/devices/g710-001`

- `profile.json` - standalone raw-HID клавиатура: VID `046d` (1133),
  PID `c24d` (49741), usage page `0xff00` (65280), `usage_id: 0`
  (неизвестен до захвата, строка 8 § 1 спеки), `kind: "keyboard"`,
  `driver_id: "g710-legacy"`, синтетическая идентичность
  `OPENLOGI-FIXTURE-RAWHID-001`; все настройки `unsupported` (у standalone
  raw-HID нет HID++-фич);
- `manifest.json` - `profile_id: "g710-001-profile"`, `cases: []`, ledger с
  принципалом `device-1` на `raw_hid`-роуте и `raw_hid_profile_identity`
  с двумя вхождениями (`raw_hid_address_identity`, `raw_hid_route_identity`);
- фикстура **строго проходит** `openlogi_fixture::fs::Fixture::load`
  (`fixture::verify::contributed_fixture_corpus_is_complete_and_valid` - ok):
  по `docs/specs/g710-protocol.md` § 8 профиль `RawHid` в corpus replay пока
  отвергается, поэтому specimen profile-only, без `cases/`.

Сами синтетические записи по `docs/specs/g710-protocol.md` § 4-6 лежат рядом,
вне обхода корпуса (`load_corpus` читает только `fixtures/devices/*`):
`fixtures/raw-hid/g710-001/records.json` - 4 кейса, 19 шагов:

- `m1-m3` - report 3: M1-M3 (`0x11..0x13`), M-R (`0x21`); feature 6: `0x30` ->
  nibble `0x3`;
- `g-keys` - report 3: G1-G6 (`0x01..0x06`); feature 9: маппинг
  `3a00 3b00 3c00 3d00 3e00 3f00` (G1-G6 -> F1-F6, 2 байта/клавишу) и
  13 нулевых байт (выкл. зеркалирования);
- `backlight` - feature 8: `00`, `02`, `04`; feature 6: `0x40` -> nibble `0x4`;
- `game-mode` - `0x0305`: `05 01 19 49 51 ff ff` (On) и
  `05 00 19 49 51 ff ff` (Off).

`fixtures/README.md` дополнен разделом про `g710-001` (что это, где записи,
чего захват ещё не подтвердил).

### 3. Replay-тест (`crates/gearport-legacy/tests/replay.rs`)

- `replays_every_recorded_g710_case` - читает `records.json` (свой мини-парсер
  JSON, без новых зависимостей), гоняет каждый шаг через `decode_record` и
  `decode_report`, сверяет с ожиданием, проверяет полноту набора кейсов (4) и
  число шагов (19);
- `backlight_cache_survives_the_default_only_feature_8_get` - feature 8 GET
  всегда дефолт (`0x00`) и не должен считаться последней установкой;
  `record_set(2)` -> 2, nibble feature 6 `0x40` -> 4;
- `fixture_identity_matches_the_crate_constants` - VID/PID/usage page профиля и
  роут манифеста совпадают с константами крейта, `usage_id == 0`.

## Чем проверено

- `D:/work/gearport/cargo-msvc.cmd test -p gearport-legacy --manifest-path
  D:/work/gearport-wt/w3/Cargo.toml`: 34 unit + 3 integration = **37 passed,
  0 failed**.
- `cargo-msvc.cmd test -p openlogi-cli fixture::verify::tests::
  contributed_fixture_corpus_is_complete_and_valid`: **ok** (строгая загрузка
  `g710-001` вместе со всем корпусом).
- Примечание: `cargo-msvc.cmd` делает `cd /d D:\work\gearport`, поэтому для
  worktree w3 запуск идёт с `--manifest-path D:/work/gearport-wt/w3/Cargo.toml`;
  без него тестируется основной чекаут `develop`, а не w3.

## Что осталось вне зоны (важно)

- `cargo test -p openlogi-cli contributed_corpus_replays_every_declared_operation`
  теперь падает на `g710-001: missing reviewed operation expectations`:
  тест требует запись для каждого specimen из `fixtures/devices` в
  `crates/openlogi-cli/src/cmd/fixture/record_case/corpus_diagnostics.json`, а
  этот файл вне разрешённой зоны. Нужна запись вида
  `"g710-001": { "cases": [], "features": [], "controls": null, "raw_battery": null }`
  (cases пустые - фикстура profile-only) либо исключение raw-HID specimen в
  самом тесте.
- Raw-HID записи (`report 3`, feature 6/8/9, `0x0305`) в `HidCassette` не
  помещаются (`ReportSupport` знает только `0x10/0x11/0x12`), поэтому до
  поддержки raw-HID в реплее они лежат в `fixtures/raw-hid/g710-001/`.
- `usage_id` второго интерфейса, битовая раскладка report 3/feature 6/LED и
  длина `0x0305` - до USBPcap-захвата (см. `g710-hidpp10-ids.md` § 9).
- Запись в устройство (яркость, маппинг, зеркалирование) не реализовывалась:
  крейт остаётся read-only.

## Коммит

`git add -A && git commit -m 'wave6: wp5-legacy-fixture'`
(`crates/gearport-legacy/src/{lib,record}.rs`, `crates/gearport-legacy/tests/replay.rs`,
`fixtures/devices/g710-001/{manifest,profile}.json`,
`fixtures/raw-hid/g710-001/records.json`, `fixtures/README.md`, этот отчёт).
