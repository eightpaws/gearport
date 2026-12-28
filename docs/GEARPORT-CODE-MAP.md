# Gearport - карта кода (v3)

Срез: форк `eightpaws/gearport` от `AprilNEA/OpenLogi`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`.
Версия карты: v3, 28.12.2026 (после волн 1-8; `git log`-хвост `69b52821`).
Объём: 24 крейта + xtask, 402 023 строки Rust
(`find crates xtask -name '*.rs' | xargs cat | wc -l`);
суммарно 5 540 тест-атрибутов (`#[test]`/`#[tokio::test]`/`#[gpui::test]`
в `*.rs`).
Плюс `tools/`: 6 Python-модулей + 3 тест-файла (только чтение, секреты
маскируются, запись - только в песочницу). Фикстуры: 21 каталог
`fixtures/devices/` + 1 каталог `fixtures/raw-hid/`.
Карта нужна, чтобы до 8 потоков qwen4 не писали заново то, что уже есть,
и не ломали апстрим.

## 1. Крейты и зоны ответственности

| Крейт | Rust | Тест-атрибуты* | Прогон* | Что внутри | Наше действие |
|---|---:|---:|---:|---|---|
| openlogi-desktop | 91 859 | 964 | - | GPUI GUI: app, features (action_ring, binding_editor, camera, keyboard, lighting, mouse, pointer, profiles), services, state | расширять: импорта UI, гарнитуры |
| openlogi-agent-core | 61 355 | 959 | - | оркестратор, watchers (gesture, inventory, keyboard, light, pairing), flow, hardware, runtime, scroll | расширять минимально |
| openlogi-device | 59 454 | 873 | - | inventory/probe (в т.ч. `hid_only` с 046d:c24d в тестах), pairing, replay, session, write (dpi, lighting, litra, report_rate, sidetone, smartshift, easy_switch, pointer_scaling, button_spy) | расширять: USB-путь G710 (после капчура), audio |
| openlogi-hidpp | 28 453 | 414 | - | 60+ фич HID++: adc_measurement, adjustable_dpi, backlight, battery_*, change_host, color_led_effects, disable_keys_by_usage, equalizer, gaming_*_keys, macro_record, mouse_button_spy, onboard_profiles, report_rate, sidetone, smartshift и др. | не ломать, добавлять точечно |
| openlogi-core | 28 484 | 531 | 527 | config (file, migrate, settings, schema), binding (action, control, gesture; `G502_X_LIGHTSPEED`), device, hid | расширять: позиции, capabilities |
| openlogi-agent | 19 996 | 205 | - | демон, трей, автозапуск, takeover, shutdown | не трогать без нужды |
| openlogi-hook | 17 768 | 239 | - | хуки ввода, конфликт с Options+ | не трогать |
| openlogi-cli | 14 301 | 243 | 241 | cmd: api, assets, backlight, camera, devices (--json), diag, fixture, input_monitoring, light, list, snapshot, **migrate (detect/plan --json)** | расширять: сквозной `migrate`, `diag` |
| **gearport-migrate** | 5 086 | 73 | **73** | **есть (в волнах 5-8, WP7).** `plan` (только чтение `settings.db`: `ghub.rs`, `lgs.rs` + `lgs/{windows,other}.rs`, `files.rs`, `wal.rs`, `timestamp.rs`, `sqlite_ro`, `sqlite_hdr`, `secrets`); `detect` (иерархия); `backup` (байт-в-байт + хэш); **`sandbox` (apply/verify/rollback, 1587 строк)**; `main.rs` - бинарь `gearport-migrate detect/backup/plan [--db] [--json]`, коды 0/2/6. Контракт: `docs/specs/migrate-contract.md` (обложка `kind/schema_version/ok/data`) | следующий шаг: `apply` вне песочницы |
| openlogi-inject | 13 164 | 182 | - | инъекция клавиш, макросы | расширять под макросы |
| openlogi-camera | 8 481 | 132 | - | UVC-камеры | расширять контролы |
| openlogi-flow | 8 001 | 87 | 86 | Flow | не трогать в MVP |
| openlogi-hid | 7 794 | 71 | - | сырой HID, платформа | не трогать |
| openlogi-overlay | 7 305 | 86 | - | OSD | не трогать |
| openlogi-fixture | 5 694 | 43 | - | фикстуры, `HidCassette`, `RequestMatch` | расширять под новые устройства |
| openlogi-ipc | 3 747 | 49 | - | RPC агент <-> GUI; версия протокола | новые вызовы |
| openlogi-assets | 2 087 | 33 | - | ассеты | не трогать |
| openlogi-permissions | 1 325 | 24 | - | права ОС | не трогать |
| **gearport-legacy** | 1 597 | 46 | **46 (43+3)** | **есть (волны 3/7/8).** G710+ (046d:c24d): декод (`events` репорт 3, `led` 6, `backlight` 8, `mapping` 9, `game_mode` 0x0305) **и энкод** (`encode.rs`: `encode_gkey_mapping`, `MIRROR_DISABLE_PAYLOAD`, `encode_leds_value`, `encode_backlight`, `encode_game_mode`; обратимость `decode(encode(x))==x`). Только чистые байты, I/O нет; `[hypothesis]` ждут USBPcap | следующий шаг: запись/реестр |
| **gearport-qa** | 1 457 | 35 | **35** | **есть (волны 2/7/8).** QA-стенд: `corpus_dir`, `fixture_dir`, `load_fixture`, `Replayer::send` (FIFO, `RequestMatch`), `replay_cassette/fixture`, `corpus_ids`; `differential.rs` (сравнение двух треков, `SAME/CROSS-DEVICE`, markdown); `fuzz.rs` (фикс. `RngSeed 0x474541524f5254`, 5 property-тестов, ~96 итераций: `CassetteExchange`/`FixtureManifest`/`Config`/`KeyTrigger`). Только тест-инфра, в бандл не ship | добавлять проверки сюда |
| openlogi-device-registry | 975 | 30 | - | receiver, camera, headset, keypad, litra, g600 | расширять: G710, g700, g602, g110 |
| openlogi-ui | 458 | 8 | - | локали/иконки | расширять |
| openlogi-hidpp-derive | 365 | 10 | - | макросы фич | - |
| openlogi | 11 | 0 | - | точка входа (переименование в gearport - не начато) | переименовать |
| xtask | 12 806 | 203 | - | CI, релиз, упаковка; `cargo xtask ci` | добавить сборку Gearport |

\* Тест-атрибуты: `#[test]`/`#[tokio::test(...)]`/`#[gpui::test]`, по
`*.rs` в крейте (счёт строк, может отличаться от прогона на `ignored`
или в `#[cfg(test)]`-модулях).
\* Прогон: `D:\work\gearport\cargo-msvc.cmd test -p <крейт>` 28.12.2026:
`openlogi-core` 527/527, `openlogi-cli` 241/241, `gearport-migrate`
73/73, `gearport-legacy` 43+3/46 (реплей), `gearport-qa` 35/35,
`openlogi-flow` 61+19+6/86. Остальные крейты этим прогоном не
запускались.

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

## 2. Поток данных

```
USB/BT/ресивер
  -> openlogi-hid (сырой HID, Windows)
  -> openlogi-hidpp (фичи 1.0/2.0/4.0)
  -> openlogi-device (сессия, чтение/запись)
  -> openlogi-agent-core (оркестратор, профили, watchers)
  -> openlogi-ipc
  -> openlogi-desktop (GPUI) / openlogi-cli
```

- G710+ (`046d:c24d`) - отдельная ветка: сырые репорты `0xff00` ->
  `gearport-legacy` (декод/энкод; USB-путь в `openlogi-device` -
  следующий шаг, `[hypothesis]` из `g710-hidpp10-ids.md`).
- Направление: вниз - GUI/CLI -> IPC -> agent-core -> device -> hid;
  вверх - события/состояния: device -> agent-core -> IPC -> GUI.
- Конфиг: `openlogi-core::config` (TOML, `schema_version`, миграции
  `config/migrate.rs`) -> `openlogi-agent-core` -> запись через
  `openlogi-device::write`.
- Фикстуры: `openlogi-fixture` + `fixtures/devices/<model>-*/` ->
  `gearport-qa::replay_fixture` / `openlogi-cli fixture` без железа.
- Импорт чужих конфигураторов: зонды `tools/` -> `gearport-migrate`
  (`detect/plan`) -> `sandbox` (Python/Rust) -> `openlogi migrate`
  (CLI). Важно: `detect/plan` - только чтение; `apply` - только в
  песочницу, `apply` вне песочницы не реализован намеренно.

## 3. Ключевые файлы

| Путь | Зачем |
|---|---|
| `crates/openlogi-core/src/config/` | схема config.toml, миграции версий, настройки |
| `crates/openlogi-core/src/binding/gaming.rs` | `G502_LIGHTSPEED`, `G502_X_LIGHTSPEED` (0x409f, слот 0x8110), G903 |
| `crates/openlogi-core/src/hid/` | идентификаторы, `DeviceRoute` (`for_slot`) |
| `crates/openlogi-core/src/brand.rs`, `paths.rs` | `APP_ID`/`APP_NAME`, `APP_DIR`, `pick_config_path` (WP0.1) |
| `crates/openlogi-hidpp/src/feature/` | реализации фич, каждая в своём файле + `registry.rs` |
| `crates/openlogi-device/src/inventory/`, `pairing/`, `write/` | обнаружение, сопряжение, запись (в т.ч. `button_spy`) |
| `crates/gearport-legacy/src/` | G710+ decode/encode: `events`, `led`, `backlight`, `mapping`, `game_mode`, `encode` |
| `crates/gearport-migrate/src/` | `plan` (только чтение `settings.db`), `sandbox`, `secrets`, `backup` |
| `crates/gearport-qa/src/` | `differential.rs`, `fuzz.rs`, реплей корпуса |
| `crates/openlogi-cli/src/cmd/devices.rs`, `migrate.rs` | `devices --json` (контракт `devinfo-contract.md`), `migrate detect/plan` (`migrate-contract.md`) |
| `fixtures/devices/`, `fixtures/raw-hid/` | эталонные ответы + сырые записи G710+ |
| `tools/` | зонды/план/песочница/дифраннер, только чтение |
| `docs/specs/` | контракты: `migrate-contract`, `devinfo-contract`, `g710-protocol`, `g710-hidpp10-ids`, `g710-usbpcap-plan`, `g502x-live-checklist`, `ghub-settings-schema`, `lgs-settings(+sample)`, `legacy-import-map`, `vendor-modularity` |
| `docs/DECISIONS.md`, `docs/PAIRING.md`, `docs/CONFIGURATION.md` | правила поведения |

## 4. Что уже есть и что нельзя писать заново

- HID++ транспорт, реестр, 60+ фич (см. таблицу) - переписывать нельзя.
- UI экранов: клавиатура, мышь, указатель, подсветка, камера, профили,
  Action Ring, редактор биндов.
- pairing Unifying/Bolt; запись DPI/подсветки/Litra/сайдтона/report
  rate/SmartShift; хуки, инжект, Flow, OSD, трей, автозапуск.
- **G502 X LIGHTSPEED** (0x409f, 11 слотов, `dcdd1d3f`) - есть, тесты
  в `binding::gaming`.
- **`devices --json`** (`cmd/devices.rs`) - контракт + серии по
  `SerialPolicy`, `firmware: null`.
- **G710+**: спеки (3), `gearport-legacy` (46: 43+3), `fixtures/raw-hid`.
- **`gearport-migrate`**: `detect/plan/backup` + `sandbox` в Rust
  (73/73); Python-двойники `migrate_plan.py` (17) и `sandbox_apply.py`
  (22); `openlogi migrate detect/plan` (241/241).
- **QA**: `gearport-qa` (35), `tools/differential_runner.py`,
  фазз-фикс-сид, `docs/specs/fixtures-replay.md`.
- **Брендинг/идентичность**: `APP_ID=org.gearport.gearport`,
  `APP_NAME=Gearport`, `~/.config/gearport`, `pick_config_path`
  (WP0.1, волна 2).
- Устройство G600 в реестре; гарнитуры, Litra, Keypad, камеры -
  заготовки.

Проверять перед кодом: `grep -ri "<термин>" crates/` и `docs/`, затем
фикстуры. Фича уже в `openlogi-hidpp` - переписывать запрещено.

## 5. Чего нет (наши зоны)

| Зона | Куда добавлять | Статус (28.12.2026) |
|---|---|---|
| USB-путь G710+ (issue #951) | `openlogi-device` + `gearport-legacy` | **нет**: спеки/декод/энкод есть (46); USB-путь ждёт USBPcap-капчура (`g710-hidpp10-ids.md` §5) |
| G710+ запись | `gearport-legacy` + `device` | **нет**: энкод-кадры есть, в устройство не сланы (по спеке `[hypothesis]`) |
| G502 X LS все кнопки (PR #2230) | `openlogi-core/src/binding/gaming.rs` | **есть** в нашем дереве (`dcdd1d3f`, тесты `binding::gaming`); PR не влит |
| Импорт G HUB | `gearport-migrate` | **есть**: `detect/plan/backup` (73), `sandbox` (73), `openlogi migrate` (241); запись - только песочница |
| Импорт LGS | `gearport-migrate` + `tools/` | **есть**: `--lgs` (17), `legacy-import-map.md`; рантайм-импорт LGS невозможен (65 макросов), G-клавиши - в onboard |
| Импорт Options+ | `gearport-migrate` | **нет** (контракт есть; PR #1660 не влит) |
| `apply` вне песочницы | `gearport-migrate::sandbox` | **нет** (намеренно: песочница - безопасность) |
| Гашение и удаление Logitech | `gearport-migrate` + UI-мастер | **нет** |
| Инспектор устройств и JSON | `openlogi-cli::devices` | **есть** (241, `devinfo-contract.md`) |
| Менеджер ресиверов/слотов | `device-registry::receiver` + `pairing` | частично (сопряжение есть) |
| Гарнитуры/микрофоны | `gearport-audio` + `device::write` | частично (фичи есть, UI нет) |
| Брендинг/переименование бинарей | `openlogi`, xtask, packaging | **нет** (крейты/бинарь - как у апстрима) |
| Второй вендор (WP8+) | `gearport-vendor-*` | **нет** (спека `vendor-modularity.md` есть) |
| Несколько профилей на приложение | `core::config`, `agent-core`, `desktop/profiles` | нет |

### 5.1 WP статусы (волны 1-8, по отчётам `docs/reports/`)

| WP | Тема | Статус (28.12.2026) |
|---|---|---|
| WP0/WP0.1 | брендинг, идентификаторы/пути (72h-B-w2, w2b) | **частично**: `brand.rs`/`paths.rs` (APP_ID/APP_NAME/каталоги); бинари/крейты/integration не тронуты |
| WP1 | QA-стенд, корпус фикстур, дифраннер, фазз | **есть**: `gearport-qa` (35), `tools/differential_runner.py`, `fuzz.rs` |
| WP2 | `devices --json`: контракт, серии | **есть**: `cmd/devices.rs` (241), `devinfo-live.md` |
| WP4 | G502 X (#2230, тесты) | **есть**: 11 слотов, `binding::gaming`; PR не влит |
| WP5 | G710+: спеки, `gearport-legacy` (72h-B-w3/w5, 72h-C-w3b) | **частично**: 46 тестов; запись не сделана, `[hypothesis]` ждут USBPcap |
| WP6 | (упомянут в `devinfo-contract` как сырой G710; отдельных артефактов в дереве нет) | **нет данных в дереве** |
| WP7 | миграция LGS/G HUB: `gearport-migrate`, `sandbox`, зонды | **есть (частично)**: `gearport-migrate` (73) + `openlogi migrate` (241) + `sandbox` + `legacy-import-map`; `apply` вне песочницы - нет |
| WP8+ | второй вендор | **нет** (спека `vendor-modularity.md`) |

## 5.2 Вендорная граница (WP0.1)

- `VendorId` в ключе устройства: (вендор, серийный/unit ID), не PID.
- `VendorBackend`: enumerate, probe, read_info, read_capabilities,
  read_state, apply, pair/unpair, migrate_plan.
- Возможности с префиксом вендора: `logitech.hidpp.gshift`, `razer.dpi`,
  `qmk.rgb`.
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
- **волна 9** (28.12): `wave9/w8` = карта v3 (этот документ) +
  `72h-B-w8b`; остальные ветки - по плану координатора.

Детали волн: `docs/reports/` (цикловой журнал - `cycle-log.md`).
