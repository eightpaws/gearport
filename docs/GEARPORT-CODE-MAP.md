# Gearport - карта кода (первичная)

Срез: форк `eightpaws/gearport` от AprilNEA/OpenLogi, upstream commit `fe60c43f43e3d7491cd66a0e212705ffca797fa4`, 27.12.2026.
Объём: 21 крейт + xtask, 392 172 строк Rust в crates + xtask (find crates xtask -name '*.rs' | xargs cat | wc -l). Карта нужна, чтобы до 8 потоков qwen4 не писали заново то, что уже есть, и не ломали апстрим.

## 1. Крейты и зоны ответственности

| Крейт | LOC | Что внутри | Наше действие |
|---|---:|---|---|
| openlogi-desktop | 91 859 | GPUI GUI: app, features (action_ring, binding_editor, camera, keyboard, lighting, mouse, pointer, profiles), services, state | расширять: devices, migration, headset, receiver |
| openlogi-agent-core | 61 313 | оркестратор, watchers (gesture, inventory, keyboard, light, pairing), flow, hardware, runtime, scroll | расширять минимально |
| openlogi-device | 59 454 | inventory/probe, pairing, replay, session (capture, gesture, host_switch), write (dpi, lighting, litra, report_rate, sidetone, smartshift, easy_switch, pointer_scaling) | расширять: audio, legacy |
| openlogi-hidpp | 28 453 | 60+ фич HID++: adc_measurement, adjustable_dpi, backlight, battery_status/voltage, change_host, color_led_effects, disable_keys_by_usage, equalizer, gaming_g_keys, gaming_m_keys, macro_record, mouse_button_spy, onboard_profiles, report_rate, sidetone, smartshift и др. | не ломать, добавлять фичи точечно |
| openlogi-core | 28 148 | config (file, migrate, settings, schema), binding (action, control, gesture), device, hid | расширять: VendorId, capabilities |
| openlogi-agent | 19 996 | демон, трей, автозапуск, takeover, shutdown | не трогать без нужды |
| openlogi-hook | 17 768 | хуки ввода, конфликт с Options+ | не трогать |
| openlogi-inject | 13 164 | инъекция клавиш, макросы | расширять под макросы |
| openlogi-cli | 12 968 | cmd: api, assets, backlight, diag, fixture | добавить migrate, devices, diag bundle |
| openlogi-camera | 8 481 | UVC-камеры | расширять контролы |
| openlogi-flow | 8 001 | Flow | не трогать в MVP |
| openlogi-hid | 7 794 | сырой HID, платформа | не трогать |
| openlogi-overlay | 7 305 | OSD | не трогать |
| openlogi-fixture | 5 694 | фикстуры, replay | расширять под новые устройства |
| openlogi-ipc | 3 747 | RPC агент <-> GUI | версия протокола, новые вызовы |
| openlogi-device-registry | 975 | receiver, camera, headset, keypad, litra, g600 | расширять: g710, g500, g602, g700, g110 |
| openlogi-assets | 2 087 | ассеты | не трогать |
| openlogi-permissions | 1 325 | права ОС | не трогать |
| openlogi-hidpp-derive | 365 | макросы фич | не трогать |
| openlogi | 11 | точка входа | переименовать |
| openlogi-ui | 458 | локали/иконки | расширять |
| openlogi-ipc | 3 747 | RPC агент <-> GUI | новые вызовы |
| xtask | - | CI, релиз, упаковка | добавить сборку Gearport |

## 2. Поток данных

```
USB/BT/ресивер
  -> openlogi-hid (сырой HID, Windows)
  -> openlogi-hidpp (фичи HID++ 1.0/2.0/4.0) + gearport-legacy (HID++ 1.0/LGS)
  -> openlogi-device (сессия, чтение/запись) + gearport-audio/receiver
  -> openlogi-agent-core (оркестратор, профили, watchers)
  -> openlogi-ipc
  -> openlogi-desktop (GPUI) / openlogi-cli
```

Направление: вниз команды идут GUI/CLI -> IPC -> agent-core -> device -> hid; вверх события и состояния идут device -> agent-core -> IPC -> GUI. На схеме выше показан путь вверх; для команд читать снизу вверх.

Конфиг: `openlogi-core::config` (TOML, schema_version, migrate) -> `openlogi-agent-core` -> запись через `openlogi-device::write`.
Фикстуры: `openlogi-fixture` + `fixtures/devices/<model>/` -> replay без железа.

## 3. Ключевые файлы

| Путь | Зачем |
|---|---|
| `crates/openlogi-core/src/config/` | схема config.toml, миграции версий, настройки |
| `crates/openlogi-core/src/binding/` | Action, Binding, ButtonId, gaming-раскладки, gesture |
| `crates/openlogi-core/src/hid/` | идентификаторы HID, маршрутизация |
| `crates/openlogi-hidpp/src/feature/` | реализации фич HID++, каждая в своём файле |
| `crates/openlogi-hidpp/src/feature/registry.rs` | реестр фич |
| `crates/openlogi-device/src/inventory/` | обнаружение и probe устройств |
| `crates/openlogi-device/src/pairing/` | сопряжение Unifying/Bolt |
| `crates/openlogi-device/src/write/` | запись настроек в устройство |
| `crates/openlogi-device/src/write/button_spy.rs` | `diag mouse-buttons`, слоты 0x8110 |
| `crates/openlogi-device/src/write/report_rate.rs` | polling rate |
| `crates/openlogi-device/src/write/sidetone.rs` | сайдтон гарнитур |
| `crates/openlogi-device-registry/src/receiver.rs` | PID ресиверов Lightspeed/Unifying/Bolt/Nano |
| `crates/openlogi-device-registry/src/headset.rs` | известные гарнитуры |
| `crates/openlogi-device-registry/src/g600.rs` | уже есть legacy-запись G600, проверить перед написанием своего |
| `crates/openlogi-device-registry/src/litra.rs` | Litra |
| `crates/openlogi-device-registry/src/keypad.rs` | MX Creative Keypad |
| `crates/openlogi-agent-core/src/orchestrator.rs` | связывание профилей и устройств |
| `crates/openlogi-agent-core/src/watchers/` | наблюдение за окнами, клавиатурой, светом, сопряжением |
| `crates/openlogi-desktop/src/features/keyboard/` | UI клавиатур |
| `crates/openlogi-desktop/src/features/mouse/` | UI мышей |
| `crates/openlogi-desktop/src/features/profiles/` | профили |
| `crates/openlogi-desktop/src/features/camera/` | UI камер |
| `crates/openlogi-cli/src/cmd/diag/` | диагностика |
| `fixtures/devices/` | эталонные ответы устройств |
| `docs/PAIRING.md`, `docs/CONFIGURATION.md`, `docs/DECISIONS.md` | правила поведения |

## 4. Что уже есть и что нельзя писать заново

Готово и переиспользуется:
- HID++ транспорт, реестр фич, 60+ фич: DPI, DPI-светодиоды, report rate, onboard-профили, G-keys (0x8010), M-keys, macro record, reprogrammable controls, mouse button spy, backlight, per-key lighting, RGB effects, color led effects, Easy-Switch, SmartShift, battery voltage/status, unified battery, equalizer (0x8310), sidetone (0x8300), ADC measurement (0x1F20), disable keys (0x4522), change host (0x1814);
- UI экранов: клавиатура, мышь, указатель, подсветка, камера, профили, Action Ring, редактор биндов;
- pairing Unifying/Bolt, ресиверы в реестре, replay и фикстуры;
- запись DPI, подсветки, Litra, сайдтона, report rate, SmartShift;
- хуки ввода, инжект, Flow, OSD, трей, автозапуск;
- устройство G600 уже есть в реестре, гарнитуры, Litra, Keypad, камеры - есть заготовки.

Проверять перед кодом: `grep -ri "<термин>" crates/` и `docs/`, затем фикстуры. Если фича уже есть в `openlogi-hidpp`, писать её заново запрещено.

## 5. Чего нет (наши зоны)

| Зона | Куда добавлять | Статус |
|---|---|---|
| Legacy LGS/HID++ 1.0 (G710+, G110, G500/G602/G700) | новый `crates/gearport-legacy`, записи в `openlogi-device-registry`, `openlogi-device` | нет |
| G710+ (issue #951) | `gearport-legacy` + registry + `desktop/src/features/keyboard` | нет |
| G502 X LS все кнопки (PR #2230) | `openlogi-core/src/binding/gaming.rs`, `agent-core`, `desktop/mouse` | PR открыт, не влит |
| Импорт G HUB | новый `crates/gearport-migrate/src/ghub` | нет |
| Импорт LGS | `crates/gearport-migrate/src/lgs` | нет |
| Импорт Options+ | `crates/gearport-migrate/src/optionsplus` | есть PR #1660, не влит |
| Гашение и удаление Logitech | `gearport-migrate/src/cleanup`, UI-мастер | нет |
| Инспектор устройств и JSON | новый `crates/gearport-devinfo`, `cli/cmd` | нет |
| Менеджер ресиверов и слотов | `crates/gearport-receiver` + `device/pairing` + UI | частично (сопряжение есть) |
| Гарнитуры/микрофоны | `crates/gearport-audio` + `device/write/sidetone`, `equalizer`, `adc_measurement` | частично (фичи есть, UI/приложение нет) |
| Вебкамеры | `openlogi-camera` + `desktop/features/camera` | есть база |
| Макросы конечные | `openlogi-inject`, `openlogi-core` | PR #2786 открыт |
| Несколько профилей на приложение | `openlogi-core/config`, `agent-core`, `desktop/profiles` | нет |

## 5.1. Вендорная граница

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
