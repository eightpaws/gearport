# 72h-C-w7b: исправление противоречий в спеках (wave10/w7)

Дата: 28.12.2026. Ветка: `wave10/w7`, worktree `D:\work\gearport-wt\w7`.
Основание: список противоречий, собранный в прерванной сессии
`wave9/w7` (`@session:review-cloud/local-eff04ea35a238feb8e2c46136f11777d796ad28e2c8a232cc9831009d2a81453`),
перепроверенный на текущем HEAD против кода и живой системы.

Зона: `docs/specs/fixtures-replay.md`, `docs/specs/lgs-settings.md`,
`docs/specs/g502x-live-checklist.md`, `docs/specs/g710-hidpp10-ids.md`,
этот отчёт. Код не менялся; крейты не тронуты; секреты не выводились.

## 1. fixtures-replay.md

- §1: «20 каталогов» -> 21 (добавлен `g710-001`, `cases: []`,
  profile-only). Проверено: `ls fixtures/devices | wc -l` = 21.
- §1.1: удалены поля `inventory[]`/`crystal-1`/`region_lock`/
  `privacy_domain` — их нет в `FixtureManifest` (только
  `schema_version`, `id`, `profile_id`, `cases`, `identity_ledger`,
  `deny_unknown_fields`; `gearport-fixture/src/manifest.rs:18-31`).
- §1.1: `representations` описаны по факту — `bolt_receiver_uid`,
  `unifying_receiver_serial`, `device_unit_id`, `device_serial_number`,
  `raw_hid_profile_identity` (меджур `host_hidpp` не существует).
- §1.2: `route` — `settings[].route` (`Bolt`/`Unifying`/`Direct`/`RawHid`,
  `gearport-core/src/hid/route.rs:42-81`); убраны выдуманные
  `Receiver`/`Bluetooth*Dongle`.
- §2: `required` — обязательное поле без дефолта; `response` —
  опциональный (`Option<Vec<u8>>`, `schema.rs:881-883`);
  `report_support` — ширина репортов канала, не «журнал записей»
  (`write_oids` не существует).
- §3 п.5: `ReplayRawWriter { write_oids, allow_writes }` и
  `InvalidState "writes disabled"` не существуют; запись —
  `RawWriter::write_output_report`, журнал — `ReplayRawWriterHandle::written_reports()`.
- §4.1: нормализация исправлена — `normalized[3] &= 0xf0` (обнуление
  НИЖНЕЙ полунобы, `schema.rs:1001-1007`, только при длине >= 4 и
  первом байте 0x10/0x11); ребинд — `rebind_software_id(response,
  actual[3] & 0x0f)`, байт 3 или 4 при `response[2] == 0xff`
  (`channel.rs:141, 200-206`).
- §4.3: `ReplayMismatch` — только `{ actual, normalized }`
  (`channel.rs:210-215`); `request_index`/`candidates`/`matching_keys`
  убраны.
- §5: дельта-раннер реализован — `gearport-qa/src/differential.rs`
  (`trace_fixture`, `diff_traces`, `DiffReport`, тесты
  `corpus_cross_device_diff_diverges_byte_level`,
  `self_comparison_of_a_fixture_converges`); `ReplaySession` не
  существует. Раздел помечен как проектная заметка.

## 2. lgs-settings.md

- §1.3: «HKCU\Software\Logitech содержит только ветку Logitech Gaming
  Software» — неверно. `reg query HKCU\Software\Logitech` (28.12.2026):
  ПЯТЬ подветок — `DriverInstaller`, `Gaming Profile 7 Updater`,
  `Gaming Software 7 Updater`, `LGHUB`, `Logitech Gaming Software`.
- §1.4 (новый): `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\
  Uninstall\Logitech Gaming Software` существует
  (`DisplayVersion = 9.04.49`); прежнее «не обнаружен» (и версия
  про `<GUID>`) исправлено.
- §2.1: `contextid` — `G1..G29` + `Button1..Button9` (живой профиль
  `{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml`, перепроверено);
  прежнее «G1..G27» неверно.
- §2.3: `%LOCALAPPDATA%\Logitech\` содержит только `Logitech Gaming
  Software` (подкаталога `GHUB` нет); данные G HUB — в
  `%LOCALAPPDATA%\LGHUB` (не пуст: `settings.db`, `privacy_settings.db`,
  `integrations\`). Утверждение «каталог GHUB пуст» исправлено.

## 3. g502x-live-checklist.md

Сверка с кодом (28.12.2026): строки `0x8110`, `select_named_device`,
`spy stopped, onboard mode restored`, `no online HID++ device found`,
`reading hardware directly`, `DPI round-trip OK` присутствуют
(`cmd/diag/*.rs`, `cmd/list.rs`, `cmd/devices.rs`); `G502_X_LIGHTSPEED`:
`model_keys ["0409f","1409f"]`, 11 слотов,
`stock_dpi_presets [800, 1200, 1600, 2400, 3200]`
(`gearport-core/src/binding/gaming.rs`); `gshift_bindings` —
`config/device.rs:397`. Противоречий не найдено; добавлена пометка
«перепроверено», чтобы не повторять аудит.

## 4. g710-hidpp10-ids.md

- `g600.rs` подтверждён: `G600_PRODUCT_ID=0xc24a`,
  `G600_USAGE_PAGE=0xff80`, `G600_USAGE_ID=0x0080`,
  `matches_g600(vendor, pid, usage_page, usage_id)`.
- `hid_only.rs`: 0xc24d фигурирует только в тестах — пометка добавлена.
- Фикстура `g710-001` уже существует (`cases: []`,
  `route: raw_hid {1133, 49741, 65280, usage_id: 0}`); `usage_id: 0`
  помечен как placeholder до USBPcap-захвата.

## Чем проверено

- Код (только чтение): `gearport-fixture/src/manifest.rs`,
  `schema.rs`, `gearport-device/src/replay/{channel,backend}.rs`,
  `gearport-core/src/hid/route.rs`, `binding/gaming.rs`,
  `config/device.rs`, `gearport-device-registry/src/g600.rs`,
  `gearport-device/src/inventory/hid_only.rs`,
  `gearport-qa/src/differential.rs`, `cmd/diag/*`, `cmd/list.rs`,
  `cmd/devices.rs`.
- Живая система (только чтение): `reg query HKCU\Software\Logitech`,
  `reg query HKLM\...\Uninstall\Logitech Gaming Software`,
  `ls %LOCALAPPDATA%` / `%LOCALAPPDATA%\LGHUB`, профиль
  `profiles\{09D92D75-…}.xml` (`contextid`), `ghubDevices.json`.
- Фикстуры: `fixtures/devices/` (21 каталог), `g710-001/manifest.json`,
  `g502-x-lightspeed-001/cases/*.json` (7 кассет, `report_support:
  short_and_long`), `g512-001/profile.json` (`Direct 1133:49980`).
- Сборка/тесты не запускались: изменения только в `*.md`;
  `cargo-msvc.cmd` не потребовался.

## Откат

`git revert` коммита `wave10: spec-consistency` (затрагивает только
`docs/specs/*.md` и `docs/reports/72h-C-w7b.md`).
