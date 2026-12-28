# Gearport - карта кода (v5)

Срез: форк `eightpaws/gearport` от `AprilNEA/OpenLogi`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`.
Версия карты: v5, 28.12.2026 (после волн 1-14; `git log`-хвост
`ad9b0ff2` - merge `wave14/w10`, ветка `wave15/w8`).
Объём: 24 крейта + xtask, 406 910 строк Rust
(`find crates xtask -name '*.rs' | xargs cat | wc -l`);
суммарно 5 635 тест-атрибутов (`#[test]`/`#[tokio::test]`/`#[gpui::test]`
в `*.rs`).
Плюс `tools/`: 7 Python-модулей + 4 тест-файла (только чтение, секреты
маскируются, запись - только в песочницу). Фикстуры: 21 каталог
`fixtures/devices/` + 1 каталог `fixtures/raw-hid/`.
Карта нужна, чтобы до 8 потоков qwen4 не писали заново то, что уже есть,
и не ломали апстрим.

## 1. Крейты и зоны ответственности

| Крейт | Rust | Тест-атрибуты* | Прогон** | Что внутри | Наше действие |
|---|---:|---:|---:|---|---|
| openlogi-desktop | 91 885 | 966 | 945/946 (1 падение***) | GPUI GUI: app, features (action_ring, binding_editor, camera, keyboard, lighting, mouse, pointer, profiles), services, state; `APP_NAME` из `brand.rs` (волна 12) | расширять: импорта UI, гарнитуры |
| openlogi-agent-core | 61 355 | 959 | - | оркестратор, watchers (gesture, inventory, keyboard, light, pairing), flow, hardware, runtime, scroll | расширять минимально |
| openlogi-device | 59 792 | 884 | 884/884 (волна 13, `wave13-review`) | inventory/probe (в т.ч. `hid_only` с 046d:c24d в тестах), pairing, replay, session, write (dpi, lighting, litra, report_rate, sidetone, smartshift, easy_switch, pointer_scaling, button_spy), **`slots.rs` (волна 13: `list_receiver_slots` - API-заготовка слотов ресивера, потребителей пока нет)** | расширять: USB-путь G710 (после капчура), audio |
| openlogi-hidpp | 28 453 | 414 | - | 60+ фич HID++: adc_measurement, adjustable_dpi, backlight, battery_*, change_host, color_led_effects, disable_keys_by_usage, equalizer, gaming_*_keys, macro_record, mouse_button_spy, onboard_profiles, report_rate, sidetone, smartshift и др. | не ломать, добавлять точечно |
| openlogi-core | 28 531 | 533 | 529/529 | config (file, migrate, settings, schema), binding (action, control, gesture; `G502_X_LIGHTSPEED`, `default_dpi`/`default_dpi_index` - волна 12), device, hid | расширять: позиции, capabilities |
| openlogi-agent | 19 996 | 205 | - | демон, трей, автозапуск, takeover, shutdown | не трогать без нужды |
| openlogi-hook | 17 768 | 239 | - | хуки ввода, конфликт с Options+ | не трогать |
| openlogi-cli | 15 399 | 275 | 273/273 (свежий прогон, волна 15) | cmd: api, assets, backlight, camera, devices (--json + receiver-слоты, battery), diag (features, mouse-buttons), fixture, input_monitoring, light, list, snapshot, migrate (detect/plan/apply/**convert**), **бинарь `gearport`** (волна 11) | расширять: сквозной `migrate`, `diag` |
| **gearport-migrate** | 6 673 | 88 | 88/88 (свежий прогон, волна 15) | `plan` (только чтение `settings.db`), `detect`, `backup`, `sandbox` (apply/verify/rollback), **`convert` (волна 12: `MigrationPlan` -> Gearport TOML, только verified-биндинги)**, **`lgs_plan` (волна 14: `plan_lgs()` - Rust-двойник Python-плана LGS, `settings.json` + `profiles\*.xml`, read-only)**; `main.rs` - бинарь `gearport-migrate detect/backup/plan [--db] [--json]`, коды 0/2/6. Контракт: `docs/specs/migrate-contract.md` | следующий шаг: `convert` в UI; `plan_lgs` в бинарь |
| openlogi-inject | 13 164 | 182 | - | инъекция клавиш, макросы | расширять под макросы |
| openlogi-camera | 8 481 | 132 | - | UVC-камеры | расширять контролы |
| openlogi-flow | 8 001 | 87 | 86 (волна 8) | Flow | не трогать в MVP |
| openlogi-hid | 7 794 | 71 | - | сырой HID, платформа | не трогать |
| openlogi-overlay | 7 305 | 86 | - | OSD | не трогать |
| openlogi-fixture | 5 694 | 43 | - | фикстуры, `HidCassette`, `RequestMatch` | расширять под новые устройства |
| openlogi-ipc | 3 747 | 50 | - | RPC агент <-> GUI; версия протокола | новые вызовы |
| openlogi-assets | 2 087 | 33 | - | ассеты | не трогать |
| openlogi-permissions | 1 325 | 24 | - | права ОС | не трогать |
| **gearport-legacy** | 2 939 | 72 | 71/71 (68 либ + 3 `replay`, свежий прогон) | **есть.** G710+ (046d:c24d): декод (`events` репорт 3, `led` 6, `backlight` 8, `mapping` 9, `game_mode` 0x0305), энкод (`encode.rs`), **`writer.rs` (волна 12: `WritePlan`/`WriteIntent` - dry-run запись с `SimulatedDevice`, round-trip-верификация через `decode_record`, сессия-лог; +волна 14: `DeviceSnapshot`/`StepVerdict::Failed`)**, **`session.rs` (волны 13-14: `G710Session` - `apply` полным циклом: снимок -> прогон -> при рассогласовании откат устройства+кэш, лог с `Failed`; `snapshot`/`restore`)**; живой канал нет - `[hypothesis]` ждут USBPcap | следующий шаг: живой USB-канал |
| **gearport-qa** | 1 906 | 41 | 40/40 (35 либ + 3 `fixture_manifests` + 2 `g710_replay`, свежий прогон) | QA-стенд: `corpus_dir`, `fixture_dir`, `load_fixture`, `Replayer::send` (FIFO, `RequestMatch`), `replay_cassette/fixture`, `corpus_ids`; `differential.rs`; `fuzz.rs` (фикс. `RngSeed 0x474541524f5254`, 5 property-тестов, ~96 итераций); **`tests/g710_replay.rs` (волна 9: 2 интеграционных теста реплея G710+ по `fixtures/raw-hid/g710-001`)**; **`tests/fixture_manifests.rs` (волна 14: 3 теста - загрузка+реплей обязательных фикстур, согласованность манифестов, состав корпуса)** | добавлять проверки сюда |
| openlogi-device-registry | 975 | 30 | 30/30 | receiver, camera, headset, keypad, litra, g600; `pairing_slots()` (Bolt/Unifying=Some, Nano/Lightspeed=None) | расширять: G710, g700, g602, g110 |
| openlogi-ui | 458 | 8 | - | локали/иконки | расширять |
| openlogi-hidpp-derive | 365 | 10 | - | макросы фич | - |
| openlogi | 11 | 0 | - | точка входа (бинарь `openlogi`; рядом уже есть `gearport` в `openlogi-cli`) | крейты не переименовываются |
| xtask | 12 806 | 203 | - | CI, релиз, упаковка; `cargo xtask ci` | добавить сборку Gearport |

\* Тест-атрибуты: `#[test]`/`#[tokio::test(...)]`/`#[gpui::test]`, по
`*.rs` в крейте (счёт строк, может отличаться от прогона на `ignored`
или в `#[cfg(test)]`-модулях).
\** Прогон: `D:\work\gearport\cargo-msvc.cmd test -p <крейт>`
28.12.2026 в `wave15/w8` (`ad9b0ff2`); свежие прогоны - в разделе 8,
остальное - от волн 8-13 (результаты в `docs/reports/`).
\*** 945/946 у `openlogi-desktop`: единственное падение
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
- `crates/openlogi-cli/src/cmd/migrate.rs` - `openlogi migrate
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
  (отчёт `72h-D-w1`), `openlogi devices --json` (3 устройства) +
  `diag mouse-buttons` на живом железе (`72h-F-live`), USBPcap-захват не
  стартовал без elevated-сессии (`72h-E-w4`).

Волна 10 (WP2/WP5/WP7):
- `openlogi migrate apply` (3ae33fe2) - запись **только в песочницу**,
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
- Бинарь `gearport` в `openlogi-cli` (ae5f06f4): `[[bin]] name =
  "gearport"` + `main.rs` (11 строк, `openlogi_cli::run()`); бинарь
  `openlogi` не удалён.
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
  (зеркало `openlogi_core::config::SCHEMA_VERSION`), в конфиг только
  **verified**-назначения (1:1 `ButtonId::`), `inferred`/`unparsed` -
  в `unmapped_assignments`/`notes`; секреты не переносятся (маски
  плана). `convert` пока не подключён ни к одному бинарю.
- `openlogi-cli/cmd/devices.rs` (b5582a5c) - **receiver-слоты в
  `devices --json`**: `ReceiverSlots { capacity, slots[] }`, capacity =
  `find_receiver(...).pairing_slots()` (у C547/Lightspeed - `null`).
- `openlogi-core/src/binding/gaming.rs` (983f98e6) - `GamingLayout`
  получает `default_dpi_index` + `default_dpi()`: у `G502_X_LIGHTSPEED`
  - 2-я ступень (1600, прочитано из ROM-профиля 1); у остальных - 0;
  `STANDARD_BUTTONS` - `None`.
- `openlogi-desktop` (8a7bb2a4) - 10 литералов `"Gearport"` заменены на
  `brand::APP_NAME`; `main_window`-тест на `app_id`.
- `tools/tests/test_usbpcap_g710_parse.py` (2e45598a) - расширен до 34
  тестов.

### 1.3 Что нового после v4 (волны 13-14)

Волна 13 (WP5/WP2/WP7; часть - до карты v4, вошла в дерево мержами
`wave13/w2..w8`):
- `crates/gearport-legacy/src/session.rs` (`9794b407`, 500 строк) -
  `G710Session`: сессия G710+ поверх `SimulatedDevice` + кэш яркости,
  базовый `apply`.
- `crates/openlogi-device/src/slots.rs` (`6a1ef4a0`, 336 строк) -
  `list_receiver_slots`/`ReceiverSlot` (Bolt `0x60|n` + Unifying
  фолбэк); API-заготовка, потребителей нет (находка 4.5
  `wave13-review`).
- `crates/openlogi-cli/src/cmd/migrate.rs` (`a442ad06`, ветка
  `wave13/w3`) - подкоманда `migrate convert --out <файл>`: план ->
  `gearport_migrate::convert::convert` -> атомарная запись; отказ
  писать в реальные конфиг-каталоги (правило песочницы) и без
  `--force` поверх существующего файла; `schema_version = 11`; 7
  новых тестов, `openlogi-cli` 273/273.
- Отчёты: `wave13-review` (находки 4.1-4.7: кэш мутирует до ошибки,
  обрыв Bolt-фолбэка, слот с ошибкой отбрасывается и др. - все в
  dry-run-крейтах, не блокер), `72h-summary-draft`, `camera-audio-review`.

Волна 14 (WP1/WP2/WP5/WP7/WP14; мержи `wave14/w2, w4..w10`,
хвост `ad9b0ff2`):
- `crates/gearport-migrate/src/lgs_plan.rs` (`3ebec2be`, 1228 строк,
  8 тест-атрибутов) - Rust-двойник `tools/migrate_plan.py::lgs_plan`
  (контракт `migrate-contract.md` §3, §4.2): `plan_lgs()` - read-only;
  `settings.json` только по белому списку §4.2; `profiles\*.xml`
  (quick-xml 0.41): макросы, привязки (`contextid`/`shiftstate`/
  `macroguid`), pointers, backlight, скрипты (длина, не выполнить);
  `validate_plan` - 0 ошибок. Живой прогон на LGS 9.04.49: 122
  элемента. Зависимость `quick-xml = "0.41"` (корневой `Cargo.toml` не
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

## 2. Поток данных

```
USB/BT/ресивер
  -> openlogi-hid (сырой HID, Windows)
  -> openlogi-hidpp (фичи 1.0/2.0/4.0)
  -> openlogi-device (сессия, чтение/запись)
  -> openlogi-agent-core (оркестратор, профили, watchers)
  -> openlogi-ipc
  -> openlogi-desktop (GPUI) / openlogi-cli (бинари `openlogi`, `gearport`)
```

- G710+ (`046d:c24d`) - отдельная ветка: сырые репорты `0xff00` ->
  `gearport-legacy` (декод/энкод/`writer` - dry-run; USB-путь в
  `openlogi-device` - следующий шаг, `[hypothesis]` из
  `g710-hidpp10-ids.md`).
- Направление: вниз - GUI/CLI -> IPC -> agent-core -> device -> hid;
  вверх - события/состояния: device -> agent-core -> IPC -> GUI.
- Конфиг: `openlogi-core::config` (TOML, `schema_version`, миграции
  `config/migrate.rs`) -> `openlogi-agent-core` -> запись через
  `openlogi-device::write`. `gearport-migrate::convert` выдаёт
  `schema_version = 11` под загрузчик `openlogi-core`.
- Фикстуры: `openlogi-fixture` + `fixtures/devices/<model>-*/` ->
  `gearport-qa::replay_fixture` / `openlogi-cli fixture` без железа.
- Импорт чужих конфигураторов: зонды `tools/` -> `gearport-migrate`
  (`detect/plan/convert`) -> `sandbox` (Python/Rust) -> `openlogi
  migrate` (CLI). Важно: `detect/plan/convert` - только чтение;
  `apply` - только песочница (CLI и Python), `apply` вне песочницы не
  реализован намеренно.

## 3. Ключевые файлы

| Путь | Зачем |
|---|---|
| `crates/openlogi-core/src/config/` | схема config.toml, миграции версий, настройки (`schema_version = 11`) |
| `crates/openlogi-core/src/binding/gaming.rs` | `G502_LIGHTSPEED`, `G502_X_LIGHTSPEED` (0x409f, слот 0x8110), G903, `default_dpi()` |
| `crates/openlogi-core/src/hid/` | идентификаторы, `DeviceRoute` (`for_slot`) |
| `crates/openlogi-core/src/brand.rs`, `paths.rs` | `APP_ID`/`APP_NAME`, `APP_DIR`, `pick_config_path` (WP0.1) |
| `crates/openlogi-hidpp/src/feature/` | реализации фич, каждая в своём файле + `registry.rs` |
| `crates/openlogi-device/src/inventory/`, `pairing/`, `write/` | обнаружение, сопряжение, запись (в т.ч. `button_spy`) |
| `crates/gearport-legacy/src/` | G710+ decode/encode/write-dryrun: `events`, `led`, `backlight`, `mapping`, `game_mode`, `encode`, **`writer`** |
| `crates/gearport-migrate/src/` | `plan` (только чтение `settings.db`), `convert` (plan -> TOML), `sandbox`, `secrets`, `backup` |
| `crates/gearport-qa/src/`, `crates/gearport-qa/tests/` | `differential.rs`, `fuzz.rs`, реплей корпуса, `g710_replay.rs` |
| `crates/openlogi-cli/src/cmd/devices.rs`, `migrate.rs`, `main.rs` | `devices --json` + receiver-слоты (`devinfo-contract.md`, `devinfo-extension.md`), `migrate detect/plan/apply` (`migrate-contract.md`), бинарь `gearport` |
| `fixtures/devices/`, `fixtures/raw-hid/` | эталонные ответы + сырые записи G710+ |
| `tools/` | зонды/план/песочница/дифраннер/USBPcap-парсер, только чтение |
| `scripts/ci-check.cmd`, `scripts/demo-dry-run.cmd` | локальный CI-гейт; демо-прогон 4 шагов |
| `docs/specs/` | контракты: `migrate-contract`, `devinfo-contract`, `devinfo-extension`, `g710-protocol`, `g710-hidpp10-ids`, `g710-usbpcap-plan`, `g710-write-plan`, `g502x-gshift-dpi`, `g502x-live-checklist`, `ghub-settings-schema`, `lgs-settings(+sample)`, `legacy-import-map`, `legacy-devices`, `camera-audio-info`, `receiver-slots`, `vendor-modularity`, `fixtures-replay` |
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
  `firmware: null`.
- **G710+**: спеки (4: `g710-protocol`, `g710-hidpp10-ids`,
  `g710-usbpcap-plan`, `g710-write-plan`; поправки E1-E7 - волна 14),
  `gearport-legacy` (72 теста: декод, энкод, dry-run writer,
  `G710Session` с откатом), `fixtures/raw-hid`,
  `usbpcap_g710_parse.py` + 34 теста, реплей-тест в `gearport-qa`.
- **`gearport-migrate`**: `detect/plan/backup` + `sandbox` +
  **`convert`** (88: +`lgs_plan` волна 14); `openlogi migrate
  detect/plan/apply/convert` (273, apply/convert - только песочница);
  Python-двойники `migrate_plan.py` (17), `sandbox_apply.py` (22),
  Rust `plan_lgs()` (8 тест-атрибутов).
- **QA**: `gearport-qa` (40: 35 + 2 реплей + 3 `fixture_manifests`),
  `tools/differential_runner.py`, фазз-фикс-сид,
  `docs/specs/fixtures-replay.md`.
- **Брендинг/идентичность**: `APP_ID=org.gearport.gearport`,
  `APP_NAME=Gearport`, `~/.config/gearport`, `pick_config_path`
  (WP0.1, волна 2); `brand::APP_NAME` подключён в `openlogi-desktop`
  (волна 12); бинарь `gearport` в `openlogi-cli` (волна 11).
- Устройство G600 в реестре; гарнитуры, Litra, Keypad, камеры -
  заготовки; спеки `camera-audio-info.md`, `legacy-devices.md`.

Проверять перед кодом: `grep -ri "<термин>" crates/` и `docs/`, затем
фикстуры. Фича уже в `openlogi-hidpp` - переписывать запрещено.

## 5. Чего нет (наши зоны)

| Зона | Куда добавлять | Статус (28.12.2026) |
|---|---|---|
| USB-путь G710+ (issue #951) | `openlogi-device` + `gearport-legacy` | **нет**: спеки/декод/энкод/dry-run/сессия-с-откатом есть (72); USB-путь ждёт USBPcap-капчура (`g710-hidpp10-ids.md` §5) |
| G710+ запись в устройство | `gearport-legacy` + `device` | **частично**: `writer.rs` - dry-run с `SimulatedDevice` (676+ строк), `G710Session::apply` с откатом по снимку (волна 14); живой канал не реализован (`[hypothesis]`) |
| G502 X LS все кнопки (PR #2230) | `openlogi-core/src/binding/gaming.rs` | **есть** в нашем дереве (`dcdd1d3f`, тесты `binding::gaming`); PR не влит |
| Импорт G HUB | `gearport-migrate` | **есть**: `detect/plan/backup/convert` (88), `sandbox` (73), `openlogi migrate detect/plan/apply/convert` (273); запись - только песочница; `convert` подключён к CLI (волна 13) |
| Импорт LGS | `gearport-migrate` + `tools/` | **есть**: `--lgs` (17), Rust `plan_lgs()` (волна 14, 8); `legacy-import-map.md`; рантайм-импорт LGS невозможен (65 макросов), G-клавиши - в onboard |
| Импорт Options+ | `gearport-migrate` | **нет** (контракт есть; PR #1660 не влит) |
| `apply` вне песочницы | `gearport-migrate::sandbox` | **нет** (намеренно: песочница - безопасность) |
| Гашение и удаление Logitech | `gearport-migrate` + UI-мастер | **нет** |
| Инспектор устройств и JSON | `openlogi-cli::devices` | **есть** (275 атрибутов; `devinfo-contract.md` + `devinfo-extension.md` + `slots.rs` волна 13) |
| Менеджер ресиверов/слотов | `device-registry::receiver` + `pairing` | **частично**: `pairing_slots()` + слоты в `devices --json`; спека `receiver-slots.md` |
| Гарнитуры/микрофоны | `gearport-audio` + `device::write` | частично (фичи есть, UI нет; спека `camera-audio-info.md`) |
| Брендинг/переименование бинарей | `openlogi`, xtask, packaging | **частично**: бинарь `gearport` в `openlogi-cli` (волна 11), `brand::APP_NAME` в desktop (волна 12); `openlogi`-крейт/бинарь и packaging не тронуты |
| Второй вендор (WP8+) | `gearport-vendor-*` | **нет** (спека `vendor-modularity.md` есть) |
| Несколько профилей на приложение | `core::config`, `agent-core`, `desktop/profiles` | нет |

### 5.1 WP статусы (волны 1-14, по отчётам `docs/reports/`)

| WP | Тема | Статус (28.12.2026) |
|---|---|---|
| WP0/WP0.1 | брендинг, идентификаторы/пути (72h-B-w2, w2b, w8c; волна 12) | **частично**: `brand.rs`/`paths.rs`, `APP_NAME` в `openlogi-desktop`, бинарь `gearport` в `openlogi-cli`; бинарь `openlogi`/крейты/packaging не тронуты |
| WP1 | QA-стенд, корпус фикстур, дифраннер, фазз | **закрыт (волна 14)**: `gearport-qa` (40: 35 + 2 реплей + 3 `fixture_manifests`), `tools/differential_runner.py`, `fuzz.rs` |
| WP2 | `devices --json`: контракт, серии | **есть**: `cmd/devices.rs` (275 атрибутов), `devinfo-contract.md`, `devinfo-extension.md`, receiver-слоты + `battery` (волны 10/12), `slots.rs` (волна 13, `list_receiver_slots`, заготовка), `devinfo-live.md` |
| WP4 | G502 X (#2230, тесты) | **есть**: 11 слотов, `binding::gaming`, `default_dpi()` (волна 12); PR не влит |
| WP5 | G710+: спеки, `gearport-legacy`, writer, сессия (72h-B-w3/w5, 72h-C-w3b, 72h-E-w2b/w4/w7/w8) | **частично**: 72 теста, `G710Session` с откатом по снимку (волна 14), поправки спеков E1-E7 (волна 14); живая запись не сделана, `[hypothesis]` ждут USBPcap |
| WP6 | (упомянут в `devinfo-contract` как сырой G710; отдельных артефактов в дереве нет) | **нет данных в дереве** |
| WP7 | миграция LGS/G HUB: `gearport-migrate`, `sandbox`, зонды, `convert`, `lgs_plan` | **есть (частично)**: `gearport-migrate` (88: `convert` + `lgs_plan`), `openlogi migrate detect/plan/apply/convert` (273, `convert` в CLI - волна 13), `sandbox`, `legacy-import-map`; `apply` вне песочницы - нет |
| WP8+ | второй вендор | **нет** (спека `vendor-modularity.md`) |
| WP14 | блокировка автоустановки софта производителя (волна 14) | **спека**: `vendor-autoinstall-block.md`; в коде не реализовано |

## 5.2 Вендорная граница (WP0.1)

- `VendorId` в ключе устройства: (вендор, серийный/unit ID), не PID.
- `VendorBackend`: enumerate, probe, read_info, read_capabilities,
  read_state, apply, pair/unpair, migrate_plan.
- Возможности с префиксом вендора: `logitech.hidpp.gshift`,
  `razer.dpi`, `qmk.rgb`.
- Logitech живёт в существующих `openlogi-*`; новые вендоры -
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
   через `openlogi-core`/`openlogi-ipc`.
4. Новые фичи - в `openlogi-hidpp/src/feature/<имя>.rs` по шаблону
   соседей.
5. UI-компоненты - в `openlogi-desktop/src/features/<раздел>/`, без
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
- **волна 8** (28.12): `openlogi migrate plan` (`a9994fae`),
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
- **волна 15**: `wave15/w8` = карта v5 (этот документ) + `72h-B-w8e`.

Детали волн: `docs/reports/` (цикловой журнал - `cycle-log.md`).

## 8. Текущие числа тестов (28.12.2026, `wave15/w8`, `ad9b0ff2`)

Все прогоны - `D:\work\gearport\cargo-msvc.cmd test -p <крейт>
--no-fail-fast` из `D:\work\gearport-wt\w8`.

| Крейт | Тест-атрибуты* | Прогон |
|---|---:|---|
| openlogi-core | 533 | 529/529 (волна 13) |
| openlogi-cli | 275 | 273/273 (свежий прогон, волна 15) |
| openlogi-device | 884 | 884/884 (волна 13, `wave13-review`) |
| openlogi-device-registry | 30 | 30/30 (волна 13) |
| openlogi-desktop | 966 | 945/946 (1 падение, воспроизводится на чистом `HEAD`, не волновое: `app::tests::corpus::contributed_corpus_projects_identity_...`) |
| gearport-migrate | 88 | 88/88 (свежий прогон, волна 15) |
| gearport-legacy | 72 | 71/71 (68 либ + 3 `replay`; 1 атрибут не исполняется - `#[ignore]`/`cfg`) |
| gearport-qa | 41 | 40/40 (35 либ + 3 `fixture_manifests` + 2 `g710_replay`; 1 атрибут не исполняется) |
| tools/ (Python) | 100 | 100/100 (свежий прогон: `python -m unittest discover -s tools/tests`) |
| Остальные крейты | 2 793 (атрибуты) | этим прогоном не запускались (волна 8: `openlogi-flow` 61+19+6 = 86) |

\* Атрибуты могут расходиться с прогоном: `#[ignore]`, `#[cfg(test)]`
-модули вне сборки, подсказки компилятора.

Сводка (свежие 4 крейта + Python): 40 + 71 + 88 + 273 + 100 = 572
зелёных; с прогонами волн 8/13 (core 529, device 884, registry 30,
desktop 945/946, flow 86) - 2 947 имён прогонов, 2 946 зелёных
(единственное падение - `openlogi-desktop`, не волновое);
статические тест-атрибуты всех крейтов - 5 635; Python: 100/100.