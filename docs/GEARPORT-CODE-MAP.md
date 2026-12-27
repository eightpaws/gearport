# Gearport - карта кода (v2)

Срез: форк `eightpaws/gearport` от AprilNEA/OpenLogi, upstream commit `fe60c43f43e3d7491cd66a0e212705ffca797fa4`.
Версия карты: v2, 28.12.2026 (после волн 1-4; incluidas: `gearport-qa`, `gearport-legacy`, `tools/`, G502 X layout, `devices --json`).
Объём: 23 крейта + xtask, 394 239 строк Rust (`find crates xtask -name '*.rs' | xargs cat | wc -l`), плюс 3 Python-зонда в `tools/` (WP7, только чтение).
Карта нужна, чтобы до 8 потоков qwen4 не писали заново то, что уже есть, и не ломали апстрим.

## 1. Крейты и зоны ответственности

| Крейт | LOC | Тесты* | Что внутри | Наше действие |
|---|---:|---:|---|---|
| openlogi-desktop | 91 859 | 630 | GPUI GUI: app, features (action_ring, binding_editor, camera, keyboard, lighting, mouse, pointer, profiles), services, state | расширять: devices, migration-UI, гарнитуры |
| openlogi-agent-core | 61 355 | 907 | оркестратор, watchers (gesture, inventory, keyboard, light, pairing), flow, hardware, runtime, scroll | расширять минимально |
| openlogi-device | 59 454 | 860 | inventory/probe (в т.ч. `hid_only` с узлами 046d:c24d в тестах), pairing, replay, session (capture, gesture, host_switch), write (dpi, lighting, litra, report_rate, sidetone, smartshift, easy_switch, pointer_scaling, button_spy) | расширять: USB-путь G710 (после капчура), audio |
| openlogi-hidpp | 28 453 | 414 | 60+ фич HID++: adc_measurement, adjustable_dpi, backlight, battery_status/voltage, change_host, color_led_effects, disable_keys_by_usage, equalizer, gaming_g_keys, gaming_m_keys, macro_record, mouse_button_spy, onboard_profiles, report_rate, sidetone, smartshift и др. | не ломать, добавлять фичи точечно |
| openlogi-core | 28 484 | 531 | config (file, migrate, settings, schema), binding (action, control, gesture; **есть `G502_X_LIGHTSPEED`**, PR #2230, коммит dcdd1d3f), device, hid | расширять: VendorId, capabilities |
| openlogi-agent | 19 996 | 197 | демон, трей, автозапуск, takeover, shutdown | не трогать без нужды |
| openlogi-hook | 17 768 | 239 | хуки ввода, конфликт с Options+ | не трогать |
| openlogi-cli | 13 651 | 219 | cmd: api, assets, backlight, camera, **devices (--json, devinfo-контракт)**, diag, fixture, input_monitoring, light, list, snapshot | добавить `migrate` (после крейта), расширять diag |
| openlogi-inject | 13 164 | 182 | инъекция клавиш, макросы | расширять под макросы |
| openlogi-camera | 8 481 | 132 | UVC-камеры | расширять контролы |
| openlogi-flow | 8 001 | 79 | Flow | не трогать в MVP |
| openlogi-hid | 7 794 | 71 | сырой HID, платформа | не трогать |
| openlogi-overlay | 7 305 | 71 | OSD | не трогать |
| openlogi-fixture | 5 694 | 43 | фикстуры, replay, `HidCassette`, `RequestMatch` | расширять под новые устройства; `RawHid` в реплее пока отвергается |
| openlogi-ipc | 3 747 | 45 | RPC агент <-> GUI; версия протокола | новые вызовы |
| openlogi-assets | 2 087 | 33 | ассеты | не трогать |
| openlogi-permissions | 1 325 | 24 | права ОС | не трогать |
| openlogi-device-registry | 975 | 30 | receiver, camera, headset, keypad, litra, g600 | расширять: G710 (pid 0xc24d), g700, g602, g110 |
| **gearport-legacy** | 726 | 31 | **новый (wave4, WP5).** Read-only decode G710+ (046d:c24d): `backlight`, `events` (репорт 3), `led` (feature 6), `mapping` (G-keys, репорт 9), `game_mode` (0x0305). Ничего не пишет; `[hypothesis]`-типы ждут USBPcap. Не зависит от GUI/агента, только `thiserror` | заполнять по спекам g710-protocol.md / g710-hidpp10-ids.md |
| openlogi-ui | 458 | 8 | локали/иконки | расширять |
| **gearport-qa** | 280 | 6 | **новый (wave2/3, WP1/QA).** QA-стенд: `corpus_dir`, `fixture_dir`, `load_fixture`, `Replayer::send` (FIFO по `RequestMatch`), `replay_cassette`, `replay_fixture`, `corpus_ids`; тест проигрывает весь корпус `fixtures/devices` (20 фикстур). Только тест-инфра, в бандл не ship | добавлять корпусные проверки сюда |
| openlogi | 11 | 0 | точка входа (переименование в gearport - aparte) | переименовать |
| xtask | 12 806 | 203 | CI, релиз, упаковка (`cargo xtask ci` - раннер джоб) | добавить сборку Gearport |

\* Тесты = число `#[test]`/`#[tokio::test]`/`#[rstest]`-атрибутов (grep по `*.rs`); суммарно ~4 965 на crates+xtask. Точный прогон - через `cargo-msvc.cmd`.

### 1.1 Новые крейты и утилиты (появились после v1 карты)

- `crates/gearport-qa` - QA-стенд, фикстуры из `fixtures/` + реплей кассет; тест-инфраструктура, `publish = false`.
- `crates/gearport-legacy` - decode LGS/G710+ ( только чтение), запись не реализована.
- `crates/gearport-migrate` - **ЕЩЁ НЕТ.** Только контракты: `docs/specs/migrate-contract.md` (команды `detect/plan/apply/rollback`, `--dry-run/--json/--source ghub|lgs|both`) и зонды.
- `tools/` (Python, WP7, только чтение, секреты маскируются):
  - `tools/probe_common.py` - общий whitelist/секрет-бэклист (единый источник для обоих зондов);
  - `tools/ghub_probe.py` - G HUB `settings.db` (SQLite `mode=ro`, `PRAGMA query_only`, структура JSON-блоба без значений);
  - `tools/lgs_probe.py` - LGS 9.04: реестр HKCU + `%LOCALAPPDATA%...\profiles\*.xml`, `settings.json`, `ghubDevices.json`.

## 2. Поток данных

```
USB/BT/ресивер
  -> openlogi-hid (сырой HID, Windows)
  -> openlogi-hidpp (фичи HID++ 1.0/2.0/4.0)
  -> openlogi-device (сессия, чтение/запись)
  -> openlogi-agent-core (оркестратор, профили, watchers)
  -> openlogi-ipc
  -> openlogi-desktop (GPUI) / openlogi-cli
```
G710+ (046d:c24d) идёт отдельной веткой: сырые репорты `0xff00` -> `gearport-legacy` (decode) / будущий USB-путь в `openlogi-device`; через `openlogi-hidpp` G710 не отвечает.
Направление: вниз команды идут GUI/CLI -> IPC -> agent-core -> device -> hid; вверх события и состояния идут device -> agent-core -> IPC -> GUI.
Конфиг: `openlogi-core::config` (TOML, schema_version, `config/migrate.rs` миграции версий) -> `openlogi-agent-core` -> запись через `openlogi-device::write`.
Фикстуры: `openlogi-fixture` + `fixtures/devices/<model>/` (20 специменов) -> `gearport-qa::replay_fixture` / `openlogi-cli fixture` без железа.
Импорт чужих конфигураторов: `tools/ghub_probe.py`, `tools/lgs_probe.py` (зонды) -> будущий `gearport-migrate` (контракт готов, кода нет).

## 3. Ключевые файлы

| Путь | Зачем |
|---|---|
| `crates/openlogi-core/src/config/` | схема config.toml, миграции версий, настройки |
| `crates/openlogi-core/src/binding/gaming.rs` | `G502_LIGHTSPEED`, `G502_X_LIGHTSPEED` (0x409f, слот 0x8110), G903 |
| `crates/openlogi-core/src/binding/` | Action, Binding, ButtonId, gaming-раскладки, gesture |
| `crates/openlogi-core/src/hid/` | идентификаторы HID, `DeviceRoute` (`for_slot`) |
| `crates/openlogi-hidpp/src/feature/` | реализации фич HID++, каждая в своём файле |
| `crates/openlogi-hidpp/src/feature/registry.rs` | реестр фич |
| `crates/openlogi-device/src/inventory/` | обнаружение и probe устройств (включая `hid_only`) |
| `crates/openlogi-device/src/pairing/` | сопряжение Unifying/Bolt |
| `crates/openlogi-device/src/write/` | запись настроек в устройство |
| `crates/openlogi-device/src/write/button_spy.rs` | `diag mouse-buttons`, слоты 0x8110 |
| `crates/openlogi-device-registry/src/g600.rs` | уже есть legacy-запись G600, проверить перед написанием своей |
| `crates/gearport-legacy/src/` | G710+ decode: `events.rs`, `led.rs`, `backlight.rs`, `mapping.rs`, `game_mode.rs` |
| `crates/gearport-qa/src/lib.rs` | QA-реплей фикстурсного корпуса |
| `crates/openlogi-cli/src/cmd/devices.rs` | инспектор: `devices --json` (контракт `docs/specs/devinfo-contract.md`) |
| `fixtures/devices/` | эталонные ответы устройств (20 каталогов) |
| `tools/` | зонды G HUB/LGS, только чтение |
| `docs/specs/` | контракты: g710-protocol, g710-hidpp10-ids, ghub-settings-schema, lgs-settings(+sample), migrate-contract, devinfo-contract, fixtures-replay |
| `docs/PAIRING.md`, `docs/CONFIGURATION.md`, `docs/DECISIONS.md` | правила поведения |

## 4. Что уже есть и что нельзя писать заново

Готово и переиспользуется:
- HID++ транспорт, реестр фич, 60+ фич: DPI, DPI-светодиоды, report rate, onboard-профили, G-keys (0x8010), M-keys, macro record, reprogrammable controls, mouse button spy, backlight, per-key lighting, RGB effects, color led effects, Easy-Switch, SmartShift, battery voltage/status, unified battery, equalizer (0x8310), sidetone (0x8300), ADC measurement (0x1F20), disable keys (0x4522), change host (0x1814);
- UI экранов: клавиатура, мышь, указатель, подсветка, камера, профили, Action Ring, редактор биндов;
- pairing Unifying/Bolt, ресиверы в реестре, replay и фикстуры (20 специменов, реплей всего корпуса в `gearport-qa`);
- запись DPI, подсветки, Litra, сайдтона, report rate, SmartShift;
- хуки ввода, инжект, Flow, OSD, трей, автозапуск;
- **G502 X LIGHTSPEED gaming layout** (`openlogi-core/src/binding/gaming.rs`, слоты 0x8110 + тест слотов) - не переизобретать;
- **инспектор устройств `devices --json`** (`openlogi-cli/src/cmd/devices.rs`) - политика серийников по `SerialPolicy`, код `firmware: null`;
- **G710+ decode** (`gearport-legacy`) и **зонды G HUB/LGS** (`tools/`) - есть,кроме записи/миграции;
- устройство G600 уже в реестре, гарнитуры, Litra, Keypad, камеры - заготовки.

Проверять перед кодом: `grep -ri "<термин>" crates/` и `docs/`, затем фикстуры. Если фича уже есть в `openlogi-hidpp`, писать её заново запрещено.

## 5. Чего нет (наши зоны)

| Зона | Куда добавлять | Статус (28.12.2026) |
|---|---|---|
| Legacy LGS/HID++ 1.0 (G710+, G110, G500/G602/G700) | `gearport-legacy` ( частичный), `openlogi-device-registry`, `openlogi-device` | **частично**: G710+ decode есть (31 тест), запись/реестр - нет |
| G710+ (issue #951) | `gearport-legacy` + `device-registry` + `desktop/features/keyboard` | **частично**: спеки + decode готовы; USB-путь ждёт USBPcap-капчура (g710-hidpp10-ids.md §5) |
| G502 X LS все кнопки (PR #2230) | `openlogi-core/src/binding/gaming.rs` | **есть** в нашем дереве (dcdd1d3f) + тесты (wave4); PR в апстрим не влит |
| Импорт G HUB | `gearport-migrate` + `tools/ghub_probe.py` | **только зонд + спека** (`ghub-settings-schema.md`), крейта нет |
| Импорт LGS | `gearport-migrate` + `tools/lgs_probe.py` | **только зонд + спека** (`lgs-settings*.md`), крейта нет |
| Импорт Options+ | `gearport-migrate` | нет (PR #1660 не влит) |
| Миграционный крейт | `crates/gearport-migrate` | **нет**; контракт `docs/specs/migrate-contract.md` готов |
| Гашение и удаление Logitech | `gearport-migrate/src/cleanup`, UI-мастер | нет |
| Инспектор устройств и JSON | `openlogi-cli/src/cmd/devices.rs` | **есть** (контракт `devinfo-contract.md`) |
| Менеджер ресиверов и слотов | `openlogi-device-registry/receiver.rs` + `device/pairing` + UI | частично (сопряжение есть) |
| Гарнитуры/микрофоны | будущий `gearport-audio` + `device/write/sidetone`, `equalizer`, `adc_measurement` | частично (фичи есть, UI/приложение нет) |
| Вебкамеры | `openlogi-camera` + `desktop/features/camera` | есть база |
| Макросы конечные | `openlogi-inject`, `openlogi-core` | PR #2786 открыт (не влит) |
| Несколько профилей на приложение | `openlogi-core/config`, `agent-core`, `desktop/profiles` | нет |
| Брендинг/переименование | `openlogi` (11 LOC), xtask, packaging | нет (волна не начиналась) |

## 5.1 Вендорная граница

- `VendorId` в ключе устройства: (вендор, серийный/unit ID), не PID.
- Трейт `VendorBackend`: enumerate, probe, read_info, read_capabilities, read_state, apply, pair/unpair, migrate_plan.
- Возможности с префиксом вендора: `logitech.hidpp.gshift`, `razer.dpi`, `qmk.rgb`.
- Logitech в v0.1/v0.2 живёт в существующих `openlogi-*` крейтах, чтобы не ломать ребейз; новые вендоры - отдельные `gearport-vendor-*`.
- Ядро и GUI не знают имён полей вендора; ресиверы, WASAPI и UVC - общие сервисы.

## 6. Правила для 8 потоков

1. Не более 8 потоков qwen4 одновременно. Каждый поток работает в своём git worktree (`D:\work\gearport-wt\w1..w8`) и в своей ветке. Перед стартом задача резервирует список файлов в таблице блокировок; пересечение наборов запрещено, спор решает Hermes. Мерж в develop только последовательный, по одному.
2. Перед задачей поток получает список путей из этой карты и обязан проверить, нет ли уже реализации.
3. Свои крейты `gearport-*` не зависят от GUI и агента; связь только через `openlogi-core`/`openlogi-ipc`.
4. Новые фичи HID++ кладём в `openlogi-hidpp/src/feature/<имя>.rs` по шаблону соседей, не в общий файл.
5. UI-компоненты - в `openlogi-desktop/src/features/<раздел>/`, без логики устройств.
6. Тесты - рядом с модулем (`tests.rs` или `#[cfg(test)]`), фикстуры - в `fixtures/devices/<model>-001/`.
7. Каждое изменение общего файла апстрима сопровождается тестом и минимальным диффом, чтобы rebase был дешёвым.
8. После раунда - `cargo fmt`, `clippy`, `nextest`; карта обновляется, если появился новый модуль.
9. Сборка/тесты на этой машине - только `D:\work\gearport\cargo-msvc.cmd` (VC vars + MSVC-тулчейн, работает из любого worktree).

## 7. Статусы волн (кратко)

- **wave1 (wp/w1-w8)**: PR #2230 (G502 X, dcdd1d3f), G710-спека (2f151bfc), G HUB/LGS-спеки (63e2f293, 3b7ef42b), fixtures-спека (9b8bd6f6), WP0 брендинг/сборка - зафиксированы, волна смержена.
- **wave2 (wave2/w*)**: контракты `devinfo-contract.md` / `migrate-contract.md`, старт `gearport-qa`, ревью - смержено.
- **wave3 (wave3/w*)**: `devices --json` в `openlogi-cli` (85643cee), `g710-hidpp10-ids.md`, QA-реплей (71d56014), ревью - смержено.
- **wave4 (wave4/w*)**: `gearport-legacy` (2b053fba), зонды `tools/` (30d0719f), `lgs-settings-sample.md` (e60fa95f), G502 X тесты (7bcba6c3), `contracts-review`, `review-wave3` - смешержено в 767a7cdd.
- **wave5 (wave5/w1-w8, текущая)**: w8 = WP0.1, обновление этой карты (v2). Остальные ветки волны - по плану координатора.

Детали волн: `docs/reports/` (цикловой журнал - `cycle-log.md`).