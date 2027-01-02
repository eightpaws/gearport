# Gearport - карта кода (v7)

Срез: форк `eightpaws/gearport` от `AprilNEA/Gearport`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`.
Версия карты: v7, 28.12.2026 (после волн 1-18; `git log`-хвост
`bacb76d7` - merge `wave18/w8`, ветка `wave19/w8`).
Объём: 24 крейта + xtask, 410 020 строк Rust
(`find crates xtask -name '*.rs' | xargs cat | wc -l`);
суммарно 5 690 тест-атрибутов (`#[test]`/`#[tokio::test]`/`#[gpui::test]`
в `*.rs`; на хвосте волны 16 - 5 672, дельта +18 от волн 17-18).
Плюс `tools/`: 8 Python-модулей + 5 тест-файлов (только чтение, секреты
маскируются, запись - только в песочницу). Фикстуры: 21 каталог
`fixtures/devices/` + 1 каталог `fixtures/raw-hid/`.
Карта нужна, чтобы до 8 потоков qwen4 не писали заново то, что уже есть,
и не ломали апстрим.

## 1. Крейты и зоны ответственности

| Крейт | Rust | Тест-атрибуты* | Прогон** | Что внутри | Наше действие |
|---|---:|---:|---:|---|---|
| gearport-desktop | 91 885 | 966 | 945/946 (1 падение***) | GPUI GUI: app, features (action_ring, binding_editor, camera, keyboard, lighting, mouse, pointer, profiles), services, state; `APP_NAME` из `brand.rs` (волна 12) | расширять: импорта UI, гарнитуры |
| gearport-agent-core | 61 355 | 959 | - | оркестратор, watchers (gesture, inventory, keyboard, light, pairing), flow, hardware, runtime, scroll | расширять минимально |
| gearport-device | 60 124 | 891 | 891/891 (свежий прогон, волна 19) | inventory/probe (в т.ч. `hid_only` с 046d:c24d в тестах), pairing (с 16: **`pairing/requests.rs`** - чистые энкодеры `ReceiverRequest`/`slot_read`, единый владелец байтов ресивера; с 18: `requests` - `pub`, CLI печатает пакеты через него), replay, session, write (dpi, lighting, litra, report_rate, sidetone, smartshift, easy_switch, pointer_scaling, button_spy), `slots.rs` (волна 16: суб-регистр через `requests::slot_read`) | расширять: USB-путь G710 (после капчура), audio |
| gearport-hidpp | 28 453 | 414 | - | 60+ фич HID++: adc_measurement, adjustable_dpi, backlight, battery_*, change_host, color_led_effects, disable_keys_by_usage, equalizer, gaming_*_keys, macro_record, mouse_button_spy, onboard_profiles, report_rate, sidetone, smartshift и др. | не ломать, добавлять точечно |
| gearport-core | 28 531 | 533 | 529/529 (волна 13) | config (file, migrate, settings, schema), binding (action, control, gesture; `G502_X_LIGHTSPEED`, `default_dpi`/`default_dpi_index` - волна 12), device, hid | расширять: позиции, capabilities |
| gearport-agent | 19 996 | 205 | - | демон, трей, автозапуск, takeover, shutdown | не трогать без нужды |
| gearport-hook | 17 768 | 239 | - | хуки ввода, конфликт с Options+ | не трогать |
| gearport-cli | 16 656 | 301 | 299/299 (свежий прогон, волна 19; 2 из-под `#[cfg(unix)]`) | cmd: api, assets, backlight, camera, devices (--json, **с 16: секция `camera_audio` - `cameras/microphones/headsets` + `SerialPolicy`-маска; с 18: имена микрофонных эндпоинтов под `SerialPolicy`-маской**), diag (features, mouse-buttons), fixture, input_monitoring, light, list, **receiver slots (волна 17) + `pair`/`unpair --dry-run` (волна 18: печать пакетов `ReceiverRequest` без открытия устройства)**, snapshot, migrate (detect/plan/apply/convert), **бинарь `gearport`** (волна 11) | расширять: сквозной `migrate`, `diag` |
| **gearport-migrate** | 7 454 | 102 | 102/102 (`wave17-review`, 28.12; код не менялся) | `plan` (только чтение `settings.db`), `detect`, `backup` (с 15: отказ без `--force`), `sandbox` (apply/verify/rollback, с 16: **`rollback_manifest`** - журнал отката `.gearport/manifest.json`, идемпотентный, `sha256`-сверка), **`convert` (волна 12; с 15: детект конфликтов привязок)**, **`lgs_plan` (волна 14)**; `main.rs` - бинарь `gearport-migrate detect/backup/plan [--db] [--json]`, коды 0/2/6. Контракт: `docs/specs/migrate-contract.md` | следующий шаг: `convert` в UI; `plan_lgs` в бинарь |
| gearport-inject | 13 164 | 182 | - | инъекция клавиш, макросы | расширять под макросы |
| gearport-camera | 9 130 | 140 | 80/80 (волна 15) | UVC-камеры; **`inventory.rs` (волна 15: `list_cameras`/`list_microphones`/`list_headsets`, MMDevice `STGM_READ`, вне Windows - пустые списки)** | расширять контролы |
| gearport-flow | 8 001 | 87 | 86 (волна 8) | Flow | не трогать в MVP |
| gearport-hid | 7 794 | 71 | - | сырой HID, платформа | не трогать |
| gearport-overlay | 7 305 | 86 | - | OSD | не трогать |
| gearport-fixture | 5 694 | 43 | - | фикстуры, `HidCassette`, `RequestMatch` | расширять под новые устройства |
| gearport-ipc | 3 747 | 50 | - | RPC агент <-> GUI; версия протокола | новые вызовы |
| gearport-assets | 2 087 | 33 | - | ассеты | не трогать |
| gearport-permissions | 1 325 | 24 | - | права ОС | не трогать |
| **gearport-legacy** | 2 944 | 72 | 71/71 (68 либ + 3 `replay`, волна 15; код не менялся) | **есть.** G710+ (046d:c24d): декод (`events` репорт 3, `led` 6, `backlight` 8, `mapping` 9, `game_mode` 0x0305), энкод (`encode.rs`), `writer.rs` (волна 12: `WritePlan`/`WriteIntent` - dry-run запись с `SimulatedDevice`, round-trip-верификация через `decode_record`, сессия-лог), `session.rs` (волны 13-14: `G710Session` - `apply` полным циклом: снимок -> прогон -> при рассогласовании откат устройства+кэш, лог с `Failed`; `snapshot`/`restore`); живой канал нет - `[hypothesis]` ждут USBPcap | следующий шаг: живой USB-канал |
| **gearport-qa** | 1 907 | 41 | 40/40 (35 либ + 3 `fixture_manifests` + 2 `g710_replay`, волна 15; код не менялся) | QA-стенд: `corpus_dir`, `fixture_dir`, `load_fixture`, `Replayer::send` (FIFO, `RequestMatch`), `replay_cassette/fixture`, `corpus_ids`; `differential.rs`; `fuzz.rs` (фикс. `RngSeed 0x474541524f5254`, 5 property-тестов, ~96 итераций); `tests/g710_replay.rs` (волна 9: 2 интеграционных теста реплея G710+ по `fixtures/raw-hid/g710-001`); `tests/fixture_manifests.rs` (волна 14: 3 теста - загрузка+реплей обязательных фикстур, согласованность манифестов, состав корпуса) | добавлять проверки сюда |
| gearport-device-registry | 975 | 30 | 30/30 (волна 13) | receiver, camera, headset, keypad, litra, g600; `pairing_slots()` (Bolt/Unifying=Some, Nano/Lightspeed=None) | расширять: G710, g700, g602, g110 |
| gearport-ui | 458 | 8 | - | локали/иконки | расширять |
| gearport-hidpp-derive | 365 | 10 | - | макросы фич | - |
| gearport | 11 | 0 | - | точка входа (бинарь `gearport`; рядом уже есть `gearport` в `gearport-cli`) | крейты не переименовываются |
| xtask | 12 806 | 204 | - | CI, релиз, упаковка; `cargo xtask ci` | добавить сборку Gearport |

\* Тест-атрибуты: `#[test]`/`#[tokio::test(...)]`/`#[gpui::test]`, по
`*.rs` в крейте (счёт строк, может отличаться от прогона на `ignored`
или в `#[cfg(test)]`-модулях).
\** Прогон: `D:\work\gearport\cargo-msvc.cmd test -p <крейт>`
28.12.2026 в `wave19/w8` (`bacb76d7`); свежие прогоны - в разделе 8,
остальное - от волн 8/13/15 (результаты в `docs/reports/`).
\*** 945/946 у `gearport-desktop`: единственное падение
`app::tests::corpus::contributed_corpus_projects_identity_battery_...`
воспроизводится на чистом `HEAD` (зафиксировано в `72h-B-w8c`), не
волновое, чинится отдельно.

### 1.1 Что нового после v2 (волны 5-8)

- `crates/gearport-migrate` - **появился** (волна 5, WP7): 5 086 Rust /
  73 теста. Бинарь `main.rs` (`gearport-migrate`): `detect [--source
  both|ghub|lgs] [--json]`, `backup [--dest] [--json]` (дефолт
  `%TEMP%\gearport-migrate-<pid>`), `plan [--db <settings.db>] [--json]`
  (дефолт `%LOCALAPPDATA%\LGHUB\settings.db`); коды выхода 0/2/6 по
  контракту §7.
- `crates/gearport-cli/src/cmd/migrate.rs` - `gearport migrate
  detect/plan` поверх `gearport-migrate` (волна 6/8, WP7): `--source`,
  `--db`, `--json`; обложка контракта; коды 0/2.
- `crates/gearport-legacy/src/encode.rs` - энкодеры G710+ (волна 8):
  `encode_gkey_mapping` (86:2), `MIRROR_DISABLE_PAYLOAD` (13x0),
  `encode_leds_value` (`leds << 4`), `encode_backlight` (1 байт),
  `encode_game_mode` (7 байт, `05 [state] 19 49 51 ff ff`);
  обратимость - юнит-тест.
- `crates/gearport-qa/src/fuzz.rs` - фикс-сидованные property-тесты
  парсеров (волна 8): `CassetteExchange` (hex), `FixtureManifest`,
  `Config` (TOML), `KeyTrigger`, мутация кассет - 96 итераций на пропа,
  `RngSeed::Fixed(0x474541524f5254)`.
- `tools/` (Python, WP7, только чтение): `probe_common.py` (86),
  `ghub_probe.py` (173, `settings.db`, `mode=ro` + `PRAGMA
  query_only`), `lgs_probe.py` (326, HKCU + `profiles\*.xml`),
  `migrate_plan.py` (706, план G HUB/LGS, `--lgs`), `sandbox_apply.py`
  (630, `apply/verify/rollback` в песочницу), `differential_runner.py`
  (859, `trace/diff/raw` + `--markdown/--json`, поддержка
  `fixtures/raw-hid/g710-001/records.json`); `tools/tests/` -
  `test_migrate_plan.py` (17), `test_sandbox_apply.py` (22),
  `test_differential_runner.py` - `python -m unittest discover -s
  tools/tests`.
- Фикстуры: `fixtures/devices/` - 21 каталог (`g305-001`, `g502-x`,
  `g512`, `g604`, `g710`, `g815`, `g915`, `g915-tkl`, 9 x `mx-*`,
  `pop-icon-keys`, 3 x `pro-*`); `fixtures/raw-hid/g710-001/` -
  сырые репорты 3/5/6/8/9 (19 записей, 4 кейса); `fixtures/README.md`.
  Чтение корпуса - `gearport-qa::corpus_ids()` (21 специмен).
- Брендинг/идентичность (WP0.1): `APP_ID=org.gearport.gearport`,
  `APP_NAME=Gearport`, `~/.config/gearport`, `pick_config_path`
  (старый конфиг читается, новый - при первом сохранении).

### 1.2 Что нового после v3 (волны 9-12)

Волна 9 (WP5/WP7):
- `crates/gearport-qa/tests/g710_replay.rs` (`71bdba65`) - 2
  интеграционных теста: реплей G710+ (`046d:c24d`) по корпусу
  `fixtures/raw-hid/g710-001` через `Replayer`.
- Живые прогоны без записи: `migrate detect/plan` на живом `settings.db`
  (отчёт `72h-D-w1`), `gearport devices --json` (3 устройства) +
  `diag mouse-buttons` на живом железе (`72h-F-live`), USBPcap-захват не
  стартовал без elevated-сессии (`72h-E-w4`).

Волна 10 (WP2/WP5/WP7):
- `gearport migrate apply` (3ae33fe2) - запись **только в песочницу**,
  коды 0/2/4/5/6 по контракту §7; `--json`, `--force`, `--max-age`.
- `docs/specs/g710-write-plan.md` (00da9911) - процедура записи G710+:
  одна сессия на настройку, байты только из `crate::encode`,
  round-trip-верификация, сессия-лог.
- `docs/specs/devinfo-extension.md` (f29a2701) - расширение контракта
  `devices --json`.
- `devices.rs`: поле `battery` (099476d9); `features.rs`:
  `online_candidates` - единый источник.
- `scripts/ci-check.cmd` (658cb5f6) - локальный CI-гейт.

Волна 11 (WP0.1):
- Бинарь `gearport` в `gearport-cli` (ae5f06f4): `[[bin]] name =
  "gearport"` + `main.rs` (11 строк, `gearport_cli::run()`); бинарь
  `gearport` не удалён.
- `tools/usbpcap_g710_parse.py` (85ce96d5, 474 строки) - парсер
  USBPcap-захватов G710+; `tools/tests/test_usbpcap_g710_parse.py` (30
  тестов).
- Спеки: `camera-audio-info.md` (3fa1cff0), `legacy-devices.md`
  (b238a980), `g502x-gshift-dpi.md` (48bacd45).
- `scripts/demo-dry-run.cmd` (ffbfe62d) - демо-прогон 4 шагов
  (`devices --json`, `devices --install-detect`, `migrate detect`,
  `migrate plan`); лог `docs/reports/demo-dry-run.log`.

Волна 12 (WP0.1/WP2/WP5/WP7):
- `crates/gearport-legacy/src/writer.rs` (411dfeb2, 676 строк) -
  **dry-run запись G710+ внутри крейта**: `WritePlan`/`WriteIntent`
  (ремэп G-клавиш, зеркалирование 13x0, яркость, LED, игровой режим),
  байты только через `crate::encode`, пре-верификация каждого payload
  через `decode_record` (round-trip), проигрывание в `SimulatedDevice`
  (feature 6/9 - эхо-latch, 8 - дефолт прошивки, неписаный feature -
  таймаут), сессия-лог. Живого канала нет - `[hypothesis]` ждут
  USBPcap (g710-write-plan §4). Прогон: 54+3 = 57.
- `crates/gearport-migrate/src/convert.rs` (d8c8e620, 358 строк) -
  **`MigrationPlan` -> Gearport TOML**: `CONVERT_SCHEMA_VERSION = 11`
  (зеркало `gearport_core::config::SCHEMA_VERSION`), в конфиг только
  **verified**-назначения (1:1 `ButtonId::`), `inferred`/`unparsed` -
  в `unmapped_assignments`/`notes`; секреты не переносятся (маски
  плана). `convert` пока не подключён ни к одному бинарю.
- `gearport-cli/cmd/devices.rs` (b5582a5c) - **receiver-слоты в
  `devices --json`**: `ReceiverSlots { capacity, slots[] }`, capacity =
  `find_receiver(...).pairing_slots()` (у C547/Lightspeed - `null`).
- `gearport-core/src/binding/gaming.rs` (983f98e6) - `GamingLayout`
  получает `default_dpi_index` + `default_dpi()`: у `G502_X_LIGHTSPEED`
  - 2-я ступень (1600, прочитано из ROM-профиля 1); у остальных - 0;
  `STANDARD_BUTTONS` - `None`.
- `gearport-desktop` (8a7bb2a4) - 10 литералов `"Gearport"` заменены на
  `brand::APP_NAME`; `main_window`-тест на `app_id`.
- `tools/tests/test_usbpcap_g710_parse.py` (2e45598a) - расширен до 34
  тестов.

### 1.3 Что нового после v4 (волны 13-14)

Волна 13 (WP5/WP2/WP7; часть - до карты v4, вошла в дерево мержами
`wave13/w2..w8`):
- `crates/gearport-legacy/src/session.rs` (`9794b407`, 500 строк) -
  `G710Session`: сессия G710+ поверх `SimulatedDevice` + кэш яркости,
  базовый `apply`.
- `crates/gearport-device/src/slots.rs` (`6a1ef4a0`, 336 строк) -
  `list_receiver_slots`/`ReceiverSlot` (Bolt `0x60|n` + Unifying
  фолбэк); API-заготовка, потребителей нет (находка 4.5
  `wave13-review`).
- `crates/gearport-cli/src/cmd/migrate.rs` (`a442ad06`, ветка
  `wave13/w3`) - подкоманда `migrate convert --out <файл>`: план ->
  `gearport_migrate::convert::convert` -> атомарная запись; отказ
  писать в реальные конфиг-каталоги (правило песочницы) и без
  `--force` поверх существующего файла; `schema_version = 11`; 7
  новых тестов, `gearport-cli` 273/273.
- Отчёты: `wave13-review` (находки 4.1-4.7: кэш мутирует до ошибки,
  обрыв Bolt-фолбэка, слот с ошибкой отбрасывается и др. - все в
  dry-run-крейтах, не блокер), `72h-summary-draft`, `camera-audio-review`.

Волна 14 (WP1/WP2/WP5/WP7/WP14; мержи `wave14/w2, w4..w10`,
хвост `ad9b0ff2`):
- `crates/gearport-migrate/src/lgs_plan.rs` (`3ebec2be`, 1228 строк,
  8 тест-атрибутов) - Rust-двойник `tools/migrate_plan.py::lgs_plan`
  (контракт `migrate-contract.md` §3, §4.2): `plan_lgs()` - read-only;
  `settings.json` только по белому списку §4.2; `profiles\*.xml`
  (quick-xml 0.1.01): макросы, привязки (`contextid`/`shiftstate`/
  `macroguid`), pointers, backlight, скрипты (длина, не выполнить);
  `validate_plan` - 0 ошибок. Живой прогон на LGS 9.04.49: 122
  элемента. Зависимость `quick-xml = "0.1.01"` (корневой `Cargo.toml` не
  тронут).
- `crates/gearport-qa/tests/fixture_manifests.rs` (`b5c49435`, 3
  теста) - загрузка и реплей обязательных фикстур
  (`g502-x-lightspeed-001`, `g512-001`, `g710-001`), согласованность
  манифестов с ассетами, полный корпус; `gearport-qa` 40/40 - WP1
  закрыт.
- `crates/gearport-legacy` (`85dc9cb6`, +203 строки) - волна 14
  доводила `G710Session`: `DeviceSnapshot` (`SimulatedDevice::
  snapshot/restore`), `G710Session::snapshot/restore`, `apply` полным
  циклом протокола (снимок -> чтение обратно -> при рассогласовании
  откат устройства+кэша, лог с `StepVerdict::Failed`, ретраев нет), 3
  новых теста (`72h-E-w2b`).
- Спеки G710 (`a2260ad8`, `72h-E-w8`): `g710-protocol`,
  `g710-hidpp10-ids`, `g710-write-plan` - поправки по
  `g710-code-review.md` (E1-E7): байтовые коды `events.rs` -
  `[hypothesis]`, асимметрия декод/энкод `gkey_mapping`, развилки
  кадра `0x0305` (7 против 8 байт), `driver_id: "g710-legacy"` не
  зарегистрирован в реестре.
- `docs/specs/vendor-autoinstall-block.md` (`db8068ba`, WP14) -
  спека блокировки автоустановки софта производителя (Logitech G HUB
  / LGS / Options+): WU-драйверы, Device Metadata, DeviceInstall/
  PnP-гонка; «блокируется софт, а не устройство» (инбоксовый HID-
  класс Windows не трогаем); реестровые политики + бэкап/откат +
  приёмочный тест на чистой ВМ; в репозитории пока не реализовано
  (`git grep` политик - 0).
- Отчёты: `security-audit` (`1142d353`), `wave13-review`,
  `72h-C-w9c`, `72h-C-w10c`, `72h-D-w3`, `72h-D-w4g`, `72h-E-w2b`,
  `72h-E-w8`; обновлён `72h-итог.md` (`8b758b58`).

### 1.4 Что нового после v5 (волны 15-16)

Волна 15 (мержи `44224245`, `06c5acdc`; хвост `06c5acdc`):
- `crates/gearport-camera/src/inventory.rs` (`104eb033`, `7a03bf03`,
  643 строки) - `list_cameras`/`list_microphones`/`list_headsets`:
  MMDevice-перечисление (`STGM_READ`, `GetMasterVolumeLevelScalar`,
  `GetMute`), явный `unsafe` FFI; вне Windows - пустые списки.
  `gearport-camera` 80/80 (волна 15).
- `crates/gearport-cli`: `migrate plan --source ghub|lgs`
  (`3250d887`, `PlanSource` один выбор на команду, `--source both` не
  принимается); `convert` - детект конфликтов привязок (первое значение
  остаётся, съёманная карта - `notes`, тест
  `verified_binding_conflict_is_reported_not_dropped`) и классы
  клавиатуры не теряются в `unknown` (`6210a884`).
- `tools/usbpcap_g710_parse.py --fixture` (`1d5d4bf5`) - USBPcap-захват
  -> фикстура без перезаписи без `--force` (код 2), 52 теста.
- `security-fixes` (`701da8b5`): `backup_ghub_settings` отказывает при
  существующих файлах в `dest` без `--force`; `ensure_sandbox` -
  пересечение в обе стороны (песочница может быть родителем и потомком
  конфиг-каталога) по канонизированным путям; `resolve_target` -
  симлинк-побег до записи.
- Отчёт `wave15-review` (волна 16, `38c16900`): зоны `104eb033`…
  `06c5acdc` (22 файла, +2849/-173), утечек секретов нет, критических
  и высоких находок нет; M1 (единственный блокер-кандидат, тривиальная
  правка) - `clippy unnecessary_to_owned` в `gearport-migrate/src/
  convert.rs:155` (регрессия волны 15); предсуществующие ~16 ошибок
  (`plan.rs` `too_many_lines`, `sqlite_ro.rs`
  `cast_possible_truncation`) - гейт красный и до волны 15.

Волна 16 (мержи `wave16/w1..w8`; хвост `179ea8c0`):
- `20699ef4` (w1, WP6): `devices --json` - секция `camera_audio`
  (`cameras`, `microphones`, `headsets`) из
  `gearport_camera::{list_cameras, list_microphones, list_headsets}`;
  `camera_audio_sections`/`project_private_fields` - маска приватных
  полей (`unique_id`, `serial`, `id`, `device_path`) по
  `SerialPolicy`: `null` / `"<redacted>"` (`--redact-serial`) / как
  есть (`--include-private`); пустые секции - пустые массивы, не
  `null`; таблицы строк не менялись; 4 теста, `gearport-cli`
  282/284.
- `7c62581b` (w2): `tools/vendor_autostart_audit.py` (583 строки) -
  read-only аудит каналов автоустановки софта производителя против
  `vendor-autoinstall-block.md` §3-§7: `PreventDeviceMetadataFromNetwork`,
  `ExcludeWUDriversInQualityUpdate`, `SearchOrderConfig`, `DenyDeviceIDs`
  (HWID Logitech в запрет-списке = `fail`, §5 п.1), службы
  `LGHUBUpdaterService`/`LogiRegistryService`/`OptionsPlusUpdaterService`,
  авторан, `schtasks /query`; `--markdown/--json/--mock`, коды 0/1/2;
  каждая рекомендация несёт `rollback_command`; `test_vendor_autostart_audit.py`
  - 21 тест. Реальный прогон: 11 находок (9 `warn`), 0 ошибок.
- `c92e80d2` (w3, WP3): `crates/gearport-device/src/pairing/requests.rs`
  (302 строки) - чистые энкодеры запросов ресивера: `ReceiverRequest`
  (Bolt discovery/pair/cancel/unpair, `0xC0`/`0xC1`, `Short([u8;3])`/
  `Long([u8;16])`), `slot_read` (суб-регистр `0x50 | i&0x0f`, параметры
  `0x5N` в `0xB5`); `pairing::registers::send_request` - единый
  владелец байтов; `pairing.rs` (4 пути записи) и `slots.rs`
  (удалён дубль `PAIRING_SUB_REGISTER_BASE`) ходят через него;
  поведение байт-в-байт прежнее; 7 тестов, `gearport-device` 891/891.
- `80b29b0d` (w4, WP7): `crates/gearport-migrate/src/rollback_manifest.rs`
  (409 строк) - журнал отката песочницы `.gearport/manifest.json`:
  `RollbackManifest`/`ManifestEntry` (`kind`, `schema_version`,
  `plan_sha256`, `status`, `entries[]` с `sha256`, `was_absent`,
  `backup_sha256`); `write_manifest`/`read_manifest` (валидация путей
  внутри песочницы), `rollback(sandbox)` - байт-в-байт из бэкапа,
  удаление `was_absent`, идемпотентен; статусы `applied`/`partial`/
  `rolled_back`; `SandboxError::MissingManifest`/`BadManifest` (код 2),
  рассогласование бэкапа - код 6; `apply_sandbox` пишет журнал,
  `rollback_sandbox` синхронизирует статус; 6 тестов, 100/100.
- `449b1375` (w5): `ci-final` - обновлён `72h-итог.md`; код не
  менялся.
- `af7c67eb` (w6): `autoinstall-review` - отчёт по спеке
  `vendor-autoinstall-block.md`.
- `38c16900` (w7): `wave15-review` (см. выше).
- `f14bed32` (w8, WP6): `docs/specs/camera-audio-cli.md` (288 строк) -
  спека JSON-формы `camera_audio`: владелец формы (обложка -
  `devinfo-contract`, `details` - `devinfo-extension`, поля -
  `camera-audio-info`), что печатает `gearport devices --json`
  (факт: `camera_audio` в `AgentSnapshot` не входит, `DeviceKind` не
  имеет `Microphone`, порядок строк `receiver, paired, standalone,
  camera, hid-only`); `details` - не v1; примеры помечены
  `[synthetic]`, где не из живого источника.
- Точечные правки формата в `gearport-cli` (`mouse_buttons.rs`,
  `lib.rs`, `main.rs` - rustfmt, поведение не менялось).

### 1.5 Что нового после v6 (волны 17-18)

Волна 17 (мержи `wave17/w1..w8`, хвост `7a859b05`; см.
`docs/reports/wave17-review.md`):
- `42790e12` (w3): `crates/gearport-cli/src/cmd/receiver.rs` -
  **`receiver slots`**: обзор слотов пейринга ресиверов напрямую из
  регистров 0xB5 (`list_receiver_slots`), с мьютекс-гардом на канал;
  только чтение.
- `cc5a9e54` (w1): `gearport-cli/src/cmd/devices.rs` - правки
  `project_private_fields` (корректное поведение `Redact` поверх `null`).
- `c4b7bc69` (w4): `gearport-migrate/src/lgs_plan.rs` - `source_ref.path`
  относительный (`./<имя>`), тест `source_ref_paths_stay_inside_the_artifact`.
- `e360df23` (w7): `docs/reports/privacy-readonly-review.md` -
  read-only аудит приватности; три риска §6 (критических нет).
- `df6450b8` (w6): `docs/reports/acceptance.md` - критерии приёмки.
- `0f428e71` (w2): `tools/vendor_autostart_audit.py --plan` - команды
  печатает, не исполняет; 33 теста.
- `e3f3005e` (w8): карта v6 (`GEARPORT-CODE-MAP.md` + `72h-B-w8f`).
- Итог ревью: `fmt` красный (93 блока, 23 новых), `clippy` красный
  (долг файлов волн 15-16: `sqlite_ro.rs`, `plan.rs`, `convert.rs`);
  функционально волна 17 зелёная (`gearport-cli` 289, `gearport-migrate`
  102/102).

Волна 18 (мержи `wave18/w1..w8`, хвост `bacb76d7`):
- `a80bfe1c` (w3, WP3): **`gearport receiver pair|unpair --dry-run`**
  (`cmd/receiver.rs`, +473): печать точных пакетов `ReceiverRequest`
  для Bolt (`0xC0`/`0xC1`: discovery/pair/cancel/stop) и Unifying
  (`0xB2`: lock open/close; unpair - один remove-пакет) без открытия
  устройства; `--dry-run` обязателен, семья - обязательный
  позиционный аргумент (`bolt`/`unifying`), слот проверяется
  `1..=MAX_SLOTS`, `--json`-проекция. `gearport-device/src/pairing.rs`:
  `pub(crate) mod requests` -> `pub mod requests` (1 строка видимости +
  комментарий: CLI печатает байты только через энкодеры - единый
  владелец). 11 новых тестов, `gearport-cli` 299/299. Живой `pair`/
  `unpair` (отправка в устройство) - не реализован намеренно.
- `b478d5d2` (w7): **приватность `devices --json`** (`cmd/devices.rs`,
  +21/-3): `ENDPOINT_PRIVATE_FIELDS` расширено полем `name` -
  микрофонный friendly name с хоста может нести имя человека
  («Микрофон (Ирина)», `privacy-readonly-review.md` §6.3): под
  `Suppress` - `null`, под `Redact` - `<redacted>`, `--include-private`
  - как есть. Имена камер и гарнитур не PII (USB-строка/реестр) - не
  тронуты. `gearport-cli` 289, `gearport-camera` 80.
- `0408a9a1` (w8): **`scripts/demo-dry-run.cmd` расширен с 4 до 6
  команд** (7 шагов со сборкой): `devices --json`, `receiver slots
  --json`, `migrate detect --json`, `migrate plan --json`,
  `migrate plan --source lgs --json`, `list`; лог
  `docs/reports/demo-dry-run.log`. Отчёт `72h-final-demo.md`. Замечание
  из прогона (в отчёты, не код): `list` в текстовом режиме печатает
  серийник открыто (тот же класс, что волна 4).
- `efcfff53` (w2): `docs/specs/ui-inspector-plan.md` (313 строк) -
  план UI-инспектора устройств+JSON (только спека, кода нет).
- `b93952f2` (w1): сборка `gearport-desktop` через `cargo-msvc.cmd` -
  success, ~100 s (`72h-H-w1`); код не менялся.
- `d9d50966` (w5): `wave17-review` (см. выше).
- `e30b58c4` (w6): `72h-итог.md` - обновлён под волны 17-18.

## 2. Поток данных

```
USB/BT/ресивер
  -> gearport-hid (сырой HID, Windows)
  -> gearport-hidpp (фичи 1.0/2.0/4.0)
  -> gearport-device (сессия, чтение/запись)
  -> gearport-agent-core (оркестратор, профили, watchers)
  -> gearport-ipc
  -> gearport-desktop (GPUI) / gearport-cli (бинари `gearport`, `gearport`)
```

- G710+ (`046d:c24d`) - отдельная ветка: сырые репорты `0xff00` ->
  `gearport-legacy` (декод/энкод/`writer` - dry-run; USB-путь в
  `gearport-device` - следующий шаг, `[hypothesis]` из
  `g710-hidpp10-ids.md`).
- Направление: вниз - GUI/CLI -> IPC -> agent-core -> device -> hid;
  вверх - события/состояния: device -> agent-core -> IPC -> GUI.
- Конфиг: `gearport-core::config` (TOML, `schema_version`, миграции
  `config/migrate.rs`) -> `gearport-agent-core` -> запись через
  `gearport-device::write`. `gearport-migrate::convert` выдаёт
  `schema_version = 12` под загрузчик `gearport-core`.
- Фикстуры: `gearport-fixture` + `fixtures/devices/<model>-*/` ->
  `gearport-qa::replay_fixture` / `gearport-cli fixture` без железа.
- Импорт чужих конфигураторов: зонды `tools/` -> `gearport-migrate`
  (`detect/plan/convert`) -> `sandbox` (Python/Rust) -> `gearport
  migrate` (CLI). Важно: `detect/plan/convert` - только чтение;
  `apply` - только песочница (CLI и Python), `apply` вне песочницы не
  реализован намеренно.

## 3. Ключевые файлы

| Путь | Зачем |
|---|---|
| `crates/gearport-core/src/config/` | схема config.toml, миграции версий, настройки (`schema_version = 12`; ключ `auto_install_updates` принимается, игнорируется и исчезает при сохранении) |
| `crates/gearport-core/src/binding/gaming.rs` | `G502_LIGHTSPEED`, `G502_X_LIGHTSPEED` (0x409f, слот 0x8110), G903, `default_dpi()` |
| `crates/gearport-core/src/hid/` | идентификаторы, `DeviceRoute` (`for_slot`) |
| `crates/gearport-core/src/brand.rs`, `paths.rs` | `APP_ID`/`APP_NAME`, `APP_DIR`, `pick_config_path` (WP0.1) |
| `crates/gearport-hidpp/src/feature/` | реализации фич, каждая в своём файле + `registry.rs` |
| `crates/gearport-device/src/inventory/`, `pairing/`, `write/` | обнаружение, сопряжение (с 16: `pairing/requests.rs` - единый владелец байтов), запись (в т.ч. `button_spy`) |
| `crates/gearport-legacy/src/` | G710+ decode/encode/write-dryrun: `events`, `led`, `backlight`, `mapping`, `game_mode`, `encode`, `writer` |
| `crates/gearport-migrate/src/` | `plan` (только чтение `settings.db`), `convert` (plan -> TOML), `sandbox`, `rollback_manifest`, `secrets`, `backup` |
| `crates/gearport-qa/src/`, `crates/gearport-qa/tests/` | `differential.rs`, `fuzz.rs`, реплей корпуса, `g710_replay.rs` |
| `crates/gearport-cli/src/cmd/devices.rs`, `receiver.rs`, `migrate.rs`, `main.rs` | `devices --json` + receiver-слоты + `camera_audio` (волна 16; с 18: имя микрофонного эндпоинта под маской), `receiver slots` (волна 17) + `receiver pair\|unpair --dry-run` (волна 18), `migrate detect/plan/apply/convert` (`migrate-contract.md`), бинарь `gearport` |
| `fixtures/devices/`, `fixtures/raw-hid/` | эталонные ответы + сырые записи G710+ |
| `tools/` | зонды/план/песочница/дифраннер/USBPcap-парсер/`vendor_autostart_audit.py` (аудит автоустановки), только чтение |
| `scripts/ci-check.cmd`, `scripts/demo-dry-run.cmd` | локальный CI-гейт; демо-прогон 6 команд из 7 шагов (с волны 18: `receiver slots`, `migrate plan --source lgs`, `list`) |
| `docs/specs/` | контракты: `migrate-contract`, `devinfo-contract`, `devinfo-extension`, `g710-protocol`, `g710-hidpp10-ids`, `g710-usbpcap-plan`, `g710-write-plan`, `g502x-gshift-dpi`, `g502x-live-checklist`, `ghub-settings-schema`, `lgs-settings(+sample)`, `legacy-import-map`, `legacy-devices`, `camera-audio-info`, `camera-audio-cli`, `receiver-slots`, `vendor-modularity`, `vendor-autoinstall-block`, `fixtures-replay`, `ui-inspector-plan` (волна 18) |
| `docs/DECISIONS.md`, `docs/PAIRING.md`, `docs/CONFIGURATION.md` | правила поведения |

## 4. Что уже есть и что нельзя писать заново

- HID++ транспорт, реестр, 60+ фич (см. таблицу) - переписывать нельзя.
- UI экранов: клавиатура, мышь, указатель, подсветка, камера, профили,
  Action Ring, редактор биндов.
- pairing Unifying/Bolt; запись DPI/подсветки/Litra/сайдтона/report
  rate/SmartShift; хуки, инжект, Flow, OSD, трей, автозапуск.
- **G502 X LIGHTSPEED** (0x409f, 11 слотов, `dcdd1d3f`) - есть, тесты
  в `binding::gaming`; плюс `default_dpi()` (волна 12).
- **`devices --json`** (`cmd/devices.rs`) - контракт + серии по
  `SerialPolicy`, `battery`, **receiver-слоты (`capacity` +
  `slots[]`, `pairing_slots()` - единый источник в `receiver.rs`)**,
  **`camera_audio` (волна 16: `cameras`/`microphones`/`headsets` +
  `SerialPolicy`-маска приватных полей)**,
  `firmware: null`.
- **`pairing::requests` (волна 16; с 18: публичный)** - единый владелец
  байтов запросов ресивера (Bolt `0xC0`/`0xC1`, Unifying `0xB2`,
  `Short([u8;3])`/`Long([u8;16])`, `slot_read` = `0x50|i&0xf` +
  параметры `0x5N` в `0xB5`); `pairing.rs` и `slots.rs` ходят через
  него, CLI печатает через него в `pair|unpair --dry-run` - байты не
  собирать заново.
- **G710+**: спеки (4: `g710-protocol`, `g710-hidpp10-ids`,
  `g710-usbpcap-plan`, `g710-write-plan`; поправки E1-E7 - волна 14),
  `gearport-legacy` (72 теста: декод, энкод, dry-run writer,
  `G710Session` с откатом), `fixtures/raw-hid`,
  `usbpcap_g710_parse.py` (52 теста, с `--fixture`, волны 12/15),
  реплей-тест в `gearport-qa`.
- **`gearport-migrate`**: `detect/plan/backup` + `sandbox` +
  **`convert`** + **`rollback_manifest` (волна 16: журнал отката
  песочницы, `.gearport/manifest.json`, идемпотентен)** (100/100);
  `gearport migrate detect/plan/apply/convert` (284 атрибута,
  282 исполняются; `--source ghub|lgs` - волна 15; apply/convert -
  только песочница);
  Python-двойники `migrate_plan.py` (17), `sandbox_apply.py` (22),
  Rust `plan_lgs()` (8 тест-атрибутов); `security-fixes` (волна 15):
  отказ без `--force`, симлинк-побег до записи.
- **QA**: `gearport-qa` (40: 35 + 2 реплей + 3 `fixture_manifests`),
  `tools/differential_runner.py`, фазз-фикс-сид,
  `docs/specs/fixtures-replay.md`.
- **Брендинг/идентичность**: `APP_ID=org.gearport.gearport`,
  `APP_NAME=Gearport`, `~/.config/gearport`, `pick_config_path`
  (WP0.1, волна 2); `brand::APP_NAME` подключён в `gearport-desktop`
  (волна 12); бинарь `gearport` в `gearport-cli` (волна 11).
- Устройство G600 в реестре; гарнитуры, Litra, Keypad, камеры -
  заготовки; спеки `camera-audio-info.md`, `legacy-devices.md`.

Проверять перед кодом: `grep -ri "<термин>" crates/` и `docs/`, затем
фикстуры. Фича уже в `gearport-hidpp` - переписывать запрещено.

## 5. Чего нет (наши зоны)

| Зона | Куда добавлять | Статус (28.12.2026) |
|---|---|---|
| USB-путь G710+ (issue #951) | `gearport-device` + `gearport-legacy` | **нет**: спеки/декод/энкод/dry-run/сессия-с-откатом есть (72); USB-путь ждёт USBPcap-капчура (`g710-hidpp10-ids.md` §5) |
| G710+ запись в устройство | `gearport-legacy` + `device` | **частично**: `writer.rs` - dry-run с `SimulatedDevice` (676+ строк), `G710Session::apply` с откатом по снимку (волна 14); живой канал не реализован (`[hypothesis]`) |
| G502 X LS все кнопки (PR #2230) | `gearport-core/src/binding/gaming.rs` | **есть** в нашем дереве (`dcdd1d3f`, тесты `binding::gaming`); PR не влит |
| Импорт G HUB | `gearport-migrate` | **есть**: `detect/plan/backup/convert` (88), `sandbox` (73), `gearport migrate detect/plan/apply/convert` (273); запись - только песочница; `convert` подключён к CLI (волна 13) |
| Импорт LGS | `gearport-migrate` + `tools/` | **есть**: `--lgs` (17), Rust `plan_lgs()` (волна 14, 8); `legacy-import-map.md`; рантайм-импорт LGS невозможен (65 макросов), G-клавиши - в onboard |
| Импорт Options+ | `gearport-migrate` | **нет** (контракт есть; PR #1660 не влит) |
| `apply` вне песочницы | `gearport-migrate::sandbox` | **нет** (намеренно: песочница - безопасность) |
| Гашение и удаление Logitech | `gearport-migrate` + UI-мастер | **нет** |
| Инспектор устройств и JSON | `gearport-cli::devices` | **есть** (301 атрибут; `devinfo-contract.md` + `devinfo-extension.md` + `slots.rs` (волна 13); `camera_audio` (волна 16); с 18: имя микрофонного эндпоинта под `SerialPolicy` (`72h-C-w7d`), спека `camera-audio-cli.md`; спека `ui-inspector-plan.md` (волна 18) |
| Менеджер ресиверов/слотов | `device-registry::receiver` + `pairing` | **частично**: `pairing_slots()` + слоты в `devices --json`; с 16: `requests::slot_read` - единый владелец байтов; с 17: `receiver slots`; с 18: **`receiver pair\|unpair --dry-run`** - печать пакетов `ReceiverRequest` без открытия устройства (волна 18, `72h-C-w3h`); спека `receiver-slots.md`; живой `pair`/`unpair` (отправка) - следующий шаг |
| Гарнитуры/микрофоны | `gearport-audio` + `device::write` | частично (фичи есть, UI нет; спека `camera-audio-info.md`) |
| Брендинг/переименование бинарей | `gearport`, xtask, packaging | **частично**: бинарь `gearport` в `gearport-cli` (волна 11), `brand::APP_NAME` в desktop (волна 12); `gearport`-крейт/бинарь и packaging не тронуты |
| Второй вендор (WP8+) | `gearport-vendor-*` | **нет** (спека `vendor-modularity.md` есть) |
| Несколько профилей на приложение | `core::config`, `agent-core`, `desktop/profiles` | нет |

### 5.1 WP статусы (волны 1-18, по отчётам `docs/reports/`)

| WP | Тема | Статус (28.12.2026) |
|---|---|---|
| WP0/WP0.1 | брендинг, идентификаторы/пути (72h-B-w2, w2b, w8c; волна 12) | **частично**: `brand.rs`/`paths.rs`, `APP_NAME` в `gearport-desktop`, бинарь `gearport` в `gearport-cli`; бинарь `gearport`/крейты/packaging не тронуты |
| WP1 | QA-стенд, корпус фикстур, дифраннер, фазз | **закрыт (волна 14)**: `gearport-qa` (40/40), `tools/differential_runner.py`, `fuzz.rs` |
| WP2 | `devices --json`: контракт, серии | **есть**: `cmd/devices.rs` (284 атрибута), `devinfo-contract.md`, `devinfo-extension.md`, receiver-слоты + `battery` (волны 10/12), `slots.rs` (волна 13; с 16: `requests::slot_read`), `devinfo-live.md` |
| WP3 | запросы ресивера/паринга: байты, слоты | **есть (волны 16-18)**: `pairing/requests.rs` - чистые энкодеры `ReceiverRequest`/`slot_read` (Bolt `0xC0`/`0xC1`, Unifying `0xB2`, `Short`/`Long`), единый владелец байтов (с 18: `pub`); с 17: `receiver slots`; с 18: **`receiver pair\|unpair --dry-run`** - печать пакетов без открытия устройства, 11 тестов (`72h-C-w3h`); `gearport-device` 891/891 (волна 19) |
| WP4 | G502 X (#2230, тесты) | **есть**: 11 слотов, `binding::gaming`, `default_dpi()` (волна 12); PR не влит |
| WP5 | G710+: спеки, `gearport-legacy`, writer, сессия (72h-B-w3/w5, 72h-C-w3b, 72h-E-w2b/w4/w7/w8) | **частично**: 72 теста, `G710Session` с откатом по снимку (волна 14), поправки спеков E1-E7 (волна 14); живая запись не сделана, `[hypothesis]` ждут USBPcap |
| WP6 | `devices --json`: камеры/микрофоны/гарнитуры | **есть (волна 16)**: секция `camera_audio` (`cameras`/`microphones`/`headsets`), `SerialPolicy`-маска приватных полей (`72h-C-w1f`, 4 теста, 282/284); спека `camera-audio-cli.md` (`72h-C-w8f`: `details` и `AgentSnapshot` - не v1, `Microphone` в `DeviceKind` нет); `list_microphones`/`list_headsets` - только Windows, на прочих хостах пустые списки |
| WP7 | миграция LGS/G HUB: `gearport-migrate`, `sandbox`, зонды, `convert`, `lgs_plan` | **есть (частично)**: `gearport-migrate` 100/100 (`convert`, `lgs_plan`, **`rollback_manifest` - волна 16: журнал отката песочницы**); `gearport migrate detect/plan/apply/convert` (`--source ghub|lgs` - волна 15); `sandbox`; `legacy-import-map`; `apply` вне песочницы - нет (намеренно); M1 из `wave15-review` (`convert.rs:155` clippy) тривиален |
| WP8+ | второй вендор | **нет** (спека `vendor-modularity.md`) |
| WP14 | блокировка автоустановки софта производителя (волна 14) | **частично**: спека `vendor-autoinstall-block.md`; с волны 16: `tools/vendor_autostart_audit.py` (21 тест) - read-only диагностика каналов (§3-§7), каждая рекомендация с `rollback_command`; применение политик/служб не реализовано (после §10 спеки - чистая ВМ) |

## 5.2 Вендорная граница (WP0.1)

- `VendorId` в ключе устройства: (вендор, серийный/unit ID), не PID.
- `VendorBackend`: enumerate, probe, read_info, read_capabilities,
  read_state, apply, pair/unpair, migrate_plan.
- Возможности с префиксом вендора: `logitech.hidpp.gshift`,
  `razer.dpi`, `qmk.rgb`.
- Logitech живёт в существующих `gearport-*`; новые вендоры -
  `gearport-vendor-*`.
- Ядро и GUI не знают имён полей вендора.
- Подробен: `docs/specs/vendor-modularity.md`.

## 6. Правила для 8 потоков

1. Не более 8 потоков qwen4 одновременно; каждый в своём worktree
   (`D:\work\gearport-wt\w1..w8`) и ветке (`wave{k}/w{n}`).
   Пересечение наборов файлов запрещено, спор решает Hermes. Мерж в
   `develop` - только последовательный, по одному.
2. Перед задачей - получить список путей из этой карты и проверить,
   нет ли уже реализации.
3. Свои крейты `gearport-*` не зависят от GUI/агента; связь только
   через `gearport-core`/`gearport-ipc`.
4. Новые фичи - в `gearport-hidpp/src/feature/<имя>.rs` по шаблону
   соседей.
5. UI-компоненты - в `gearport-desktop/src/features/<раздел>/`, без
   логики устройств.
6. Тесты - рядом с модулем; фикстуры - в `fixtures/devices/<model>-001/`.
7. Изменения общего файла апстрима - с тестом и минимальным диффом.
8. После раунда - `cargo fmt`+`clippy`+`nextest`; карта - при изменении
   зоны.
9. Сборка/тесты на этой машине - только `D:\work\gearport\cargo-msvc.cmd`
   (VC vars + MSVC-тулчейн, работает из любого worktree).

## 7. Статусы волн (кратко)

- **волна 1** (27.12): PR #2230 (`dcdd1d3f`), G710-спека (`2f151bfc`),
  G HUB/LGS-спеки (`63e2f293`, `3b7ef42b`), fixtures-спека (`9b8bd6f6`);
  WP0 брендинг - зафиксирован; мерж - да.
- **волна 2** (27.12): контракты `devinfo-contract`/`migrate-contract`,
  старт `gearport-qa`; мерж - да.
- **волна 3** (27.12): `devices --json` (`85643cee`), `g710-hidpp10-ids`,
  QA-реплей (`71d56014`); мерж - да.
- **волна 4** (27.12): `gearport-legacy` (`2b053fba`), зонды (`30d0719f`),
  LGS-сэмпл (`e60fa95f`), G502 X-тесты (`7bcba6c3`); мерж - `767a7cdd`.
- **волна 5** (28.12): `gearport-migrate` (`817da490`, `49ece5ba`),
  раннер (`62affc42`), `devinfo-live` (`2cd03010`), карта v2
  (`b7aeb939`); мерж - `e8e5f787`.
- **волна 6** (28.12): `cli-migrate-detect` (`7a7d0cae`), Python-песочница
  (`0803f0c1`), Rust-план (`83e3cbf3`), `g710-usbpcap-plan` (`f3df0fb0`),
  `contracts-fix` (`00d2a768`); мерж - `74a461fb`.
- **волна 7** (28.12): `wp2-devinfo-fix` (`2d4a4885`), LGS-план Python
  (`79d26be8`), `tools-audit` (`71a2a3b0`), `vendor-modularity` (`a77991e5`),
  дифф-репорт (`7ef86342`); мерж - `d9094b76`.
- **волна 8** (28.12): `gearport migrate plan` (`a9994fae`),
  `diff-rawhid` (`86ccc708`), `tools-audit-fixes` (`2d7508e3`),
  `legacy-encode` (`0c95e461`), `legacy-import-map` (`1078f02b`),
  `wp1-fuzz-parser` (`c8d59ad1`), `migrate-sandbox-rust` (`f8fe56a1`);
  мерж - `69b52821` (ветка `wave8/w10`).
- **волна 9** (28.12): `qa-g710-replay` (`71bdba65`), живые прогоны
  (`48838d39`, `41d8b43d`, `9c7cce40`), `receiver-slots` (`4593ae65`),
  карта v3 (`c0df21cb`), `review-wave8` (`6de26502`); мерж - `e12cc2f6`.
- **волна 10** (28.12): `cli-migrate-apply` (`3ae33fe2`),
  `g710-write-plan` (`00da9911`), `g710-code-review` (`be2f8187`),
  `spec-consistency` (`7019dcdd`), `devinfo-extension` (`f29a2701`),
  `devinfo-live-fixes` (`099476d9`), `ci-script` (`658cb5f6`),
  `review-wave9` (`90721097`); мерж - `828922e9`.
- **волна 11** (28.12): `gearport-bin` (`ae5f06f4`), `workspace-check`
  (`844744d0`), `demo-dry-run` (`ffbfe62d`), `camera-audio-spec`
  (`3fa1cff0`), `legacy-devices-spec` (`b238a980`), `gshift-dpi-spec`
  (`48bacd45`), `usbpcap-parser` (`85ce96d5`), `review-wave10`
  (`25245587`); мерж - `f03ead82`.
- **волна 12** (28.12): `gshift-dpi-impl` (`983f98e6`),
  `devices-receiver-slots` (`b5582a5c`), `review-wave11` (`895b952d`),
  `migrate-convert` (`d8c8e620`), `g710-dryrun-writer` (`411dfeb2`),
  `desktop-brand-wire` (`8a7bb2a4`); мерж - `da0ba1fd`.
- **волна 13** (28.12): `g710-session` (`9794b407`, `session.rs`
  500 строк), `receiver-api` (`6a1ef4a0`, `slots.rs` 336), `code-map-v4`
  (`159f4ad8`), `72h-summary-draft` (`aed885e0`), `review-wave12`
  (`38e65a13`), `camera-audio-review` (`8e5e0b22`),
  `cli-migrate-convert` (`a442ad06`, ветка `wave13/w3`, мерж
  `ff7b436f`); мержи `wave13/w2..w8` - `d45e332e`, `ca9dc7ba`,
  `def070ee`, `866b1483`, `aae48254`, `09807d86`.
- **волна 14** (28.12): `qa-all-fixtures` (`b5c49435`),
  `security-audit` (`1142d353`), `review-wave13` (`b94b2d96`),
  `g710-spec-fixes` (`a2260ad8`), `vendor-autoinstall-spec`
  (`db8068ba`), `72h-summary-update` (`8b758b58`),
  `g710-session-proto` (`85dc9cb6`), `migrate-lgs-plan` (`3ebec2be`);
  мержи `wave14/w2, w4..w10` - `4d4d0382`, `8e0d84ea`, `934d2f99`,
  `071559bc`, `d73df554`, `a686c7df`, `6e68ade0`, `ad9b0ff2` (текущий
  хвост).
- **волна 15** (28.12): `camera-audio-enum` (`104eb033`, `7a03bf03`),
  `cli-migrate-source` (`3250d887`), `usbpcap-to-fixture` (`1d5d4bf5`),
  `migrate-roundtrip` (`6210a884`), `review-wave14` (`d45782af`),
  `72h-summary-final` (`9b1319bc`), `receiver-live` (`0e2e252a`),
  `security-fixes` (`701da8b5`); мержи `wave15/w1..w9`, хвост
  `06c5acdc`; карта v5 (`ad9b0ff2`, ветка `wave15/w8` =
  `72h-B-w8e`).
- **волна 16** (28.12): `devices-camera-audio` (`20699ef4`, w1, WP6),
  `vendor-autostart-audit` (`7c62581b`, w2), `receiver-encoders`
  (`c92e80d2`, w3, WP3), `migrate-rollback` (`80b29b0d`, w4, WP7),
  `ci-final` (`449b1375`, w5), `autoinstall-review` (`af7c67eb`, w6),
  `review-wave15` (`38c16900`, w7), `camera-cli-spec` (`f14bed32`,
  w8, WP6); мержи `wave16/w1..w8` - `e94fe1ba`, `270bc873`,
  `ffba1106`, `ef5eb119`, `67e7bbe9`, `9726fd1d`, `179ea8c0` (текущий
  хвост).
- **волна 17** (28.12): `devices-camera-live` (`cc5a9e54`, w1),
  `autostart-plan` (`0f428e71`, w2), `cli-receiver-slots`
  (`42790e12`, w3), `migrate-lgs-live` (`c4b7bc69`, w4),
  `acceptance-map` (`df6450b8`, w6), `privacy-readonly-review`
  (`e360df23`, w7), `code-map-v6` (`e3f3005e`, w8) + `72h-B-w8f`;
  мержи `wave17/w1..w8` - `ebbf06cd`, `25a3698a`, `5b94fbaf`,
  `62ab5191`, `78aa96b5`, `2ddddd14`, `3323d4ff`, `7a859b05` (текущий
  хвост предыдущей волны). Итог ревью: `fmt`/`clippy` красные (долг
  файлов волн 15-17), функционал зелёный.
- **волна 18** (28.12): `desktop-build` (`b93952f2`, w1),
  `ui-inspector-plan` (`efcfff53`, w2), `receiver-pair-dry-run`
  (`a80bfe1c`, w3, WP3: `receiver pair|unpair --dry-run`, 11 тестов),
  `review-wave17` (`d9d50966`, w5), `72h-итог-update` (`e30b58c4`,
  w6), `privacy-fixes` (`b478d5d2`, w7: имя микрофонного эндпоинта под
  `SerialPolicy`-маской), `final-demo` (`0408a9a1`, w8: `demo-dry-run`
  4 -> 6 команд); мержи `wave18/w1..w8` - `a3ce3c92`, `29498360`,
  `7bca98c3`, `1d0a14f8`, `ec9ac1a5`, `02979203`, `bacb76d7`
  (текущий хвост, ветка `wave19/w8`).
- **волна 19**: `wave19/w8` = карта v7 (этот документ) + `72h-B-w8g`.

Детали волн: `docs/reports/` (цикловой журнал - `cycle-log.md`).

## 8. Текущие числа тестов (28.12.2026, `wave19/w8`, `bacb76d7`)

Все прогоны - `D:\work\gearport\cargo-msvc.cmd test -p <крейт>
--no-fail-fast` из `D:\work\gearport-wt\w8`.

| Крейт | Тест-атрибуты* | Прогон |
|---|---:|---|
| gearport-core | 533 | 529/529 (волна 13) |
| gearport-cli | 301 | 299/299 (свежий прогон, волна 19; 2 атрибута под `#[cfg(unix)]`: `cmd/diag/controls.rs`, `cmd/fixture/record_case.rs`; +17 к волне 16: 11 `pair\|unpair` (волна 18) + 6 `receiver slots` (волна 17)) |
| gearport-device | 891 | 891/891 (свежий прогон, волна 19) |
| gearport-device-registry | 30 | 30/30 (волна 13) |
| gearport-desktop | 966 | 945/946 (1 падение, воспроизводится на чистом `HEAD`, не волновое: `app::tests::corpus::contributed_corpus_projects_identity_...`) |
| gearport-camera | 140 | 80/80 (волна 15) |
| gearport-migrate | 102 | 102/102 (`wave17-review`; код не менялся с волн 16-17) |
| gearport-legacy | 72 | 71/71 (волна 15; 68 либ + 3 `replay`; 1 атрибут не исполняется - `#[ignore]`/`cfg`) |
| gearport-qa | 41 | 40/40 (волна 15; 35 либ + 3 `fixture_manifests` + 2 `g710_replay`; 1 атрибут не исполняется) |
| tools/ (Python) | 151 | 151/151 (свежий прогон, волна 19: `python -m unittest discover -s tools/tests` - 27 `differential_runner` + 17 `migrate_plan` + 22 `sandbox_apply` + 52 `usbpcap_g710_parse` + 33 `vendor_autostart_audit`) |
| Остальные крейты | 2 614 (атрибуты) | этим прогоном не запускались (волна 8: `gearport-flow` 86) |

\* Атрибуты могут расходиться с прогоном: `#[ignore]`, `#[cfg(test)]`
-модули вне сборки, подсказки компилятора. Для `gearport-cli`
расхождение - два `#[cfg(unix)]`-теста.

Сводка: свежие прогоны волны 19 - 299 + 891 = 1 190 зелёных
Rust + 151/151 Python; с прогонами волн 8/13/15/17 (core 529,
registry 30, desktop 945/946, flow 86, camera 80, qa 40, legacy 71,
migrate 102 = 1 883) - 3 073 имени прогонов, 3 072 зелёных
(единственное падение - `gearport-desktop`, не волновое);
статические тест-атрибуты всех крейтов - 5 690.