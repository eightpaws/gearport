# Gearport

Нативный, локальный (без облака и телеметрии) клиент для периферии Logitech — форк
проекта `AprilNEA/OpenLogi` (`eightpaws/gearport`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`).

**Что это.** Gearport - рабочее имя форка: приложения для мышей, клавиатур и веб-камер
Logitech по протоколу HID++ (приёмники Logi Bolt / Unifying, Bluetooth, провод) и UVC:
переназначение кнопок, DPI, SmartShift, профили по приложениям, подсветка. Три процесса
в бандле: GUI (`openlogi-desktop`), демон (`openlogi-agent`), overlay (`openlogi-overlay`);
командный вход - бинарь `gearport`. Ядро и инструменты - Rust (workspace-версия
0.9.0), конфиг - один TOML-файл. Имена крейтов `openlogi-*` сохранены осознанно
(переименование не входит в объём волн); отображаемое имя и пути - `Gearport`
(`APP_ID=org.gearport.gearport`, `~/.config/gearport`, старый `openlogi/` читается при
отсутствии нового). Имя `Logitech` в этом файле - только имя производителя устройств,
не бренд продукта.

Документация по устройству кода: `docs/GEARPORT-CODE-MAP.md` (карта крейтов, зон и
статусов волн; текущая версия - v7, 28.12.2026).

## Сборка на Windows

Сборка и тесты - только через `D:\work\gearport\cargo-msvc.cmd`: обёртка, которая
загружает окружение MSVC (`VsDevCmd.bat`, amd64), фиксирует тулчейн
`stable-x86_64-pc-windows-msvc` и вызывает `cargo %*` из переданных аргументов.
Файл, закоммиченный в репозиторий, содержит `cd /d D:\work\gearport`; файл, который
фактически лежит по этому пути на этой машине, - без этой строки, поэтому сборка
идёт из текущего каталога вызова. Перед сборкой из своего worktree сверься:

```bat
D:\work\gearport\cargo-msvc.cmd locate-project --workspace
```

Ответ должен указывать на `Cargo.toml` твоего worktree.

Типичные команды (из каталога репозитория или его worktree):

```bat
D:\work\gearport\cargo-msvc.cmd build --bin gearport -p openlogi-cli
D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli
D:\work\gearport\cargo-msvc.cmd check -p openlogi-core
D:\work\gearport\cargo-msvc.cmd run -p openlogi-desktop
```

Без подключенного железа GUI запускается на мок-агенте:
`cargo-msvc.cmd run -p openlogi-agent --bin openlogi-agent-mock` (скриптованный
инвентарь на том же IPC-сокете, продакшен-путь не затрагивается).

## Команды: `gearport`

Бинарь `gearport` (`crates/openlogi-cli`, `[[bin]] name = "gearport"`) - тот же
командный набор, что и `openlogi` (крейт `openlogi` - тонкий вход, вызывающий
`openlogi_cli::run`). Ниже - четыре команды рабочего контура; полный список -
`gearport --help`.

### `gearport devices`

Read-only инспектор железа: приёмники, спаренные устройства, автономные устройства и
UVC-камеры одной строкой на устройство.

```bat
gearport devices
gearport devices --json
gearport devices --include-private
gearport devices --redact-serial
```

`--json` эмитит инвентарь одним JSON-документом (контракт `devinfo-contract`);
`--include-private` печатает серийники как есть (диагностика),
`--redact-serial` заменяет их на `<redacted>`; флаги взаимно исключают.

Секция `camera_audio` (`cameras` / `microphones` / `headsets`) маскируется по
`SerialPolicy`: `--json` по умолчанию скрывает приватные поля (`serial`, `name`,
`id`, `device_path`), `--include-private` / `--redact-serial` - явный выбор.
Контракт: `docs/specs/devinfo-contract.md`, расширение (волна 16):
`docs/specs/camera-audio-cli.md`.

### `gearport migrate`

Миграция настроек из Logitech G HUB / Logitech Gaming Software в формат
Gearport. Реальные конфиг-каталоги не трогаются никогда: `apply` пишет только в
песочницу.

```bat
gearport migrate detect [--source ghub|lgs|both] [--json]
gearport migrate plan   [--source ghub|lgs] [--db ПУТЬ] [--json]
gearport migrate apply  --plan ПЛАН.json --sandbox КАТАЛОГ [--max-age Ч] [--force] [--json]
gearport migrate convert [--db ПУТЬ] --out ДРАФТ.toml [--force] [--json]
```

- `detect` - только чтение: какие источники G HUB / LGS установлены; код 2,
  если нет ни одного источника.
- `plan` - read-only план миграции (JSON, контракт §3); `--source` - один
  источник на план (`ghub` по умолчанию, `lgs`).
- `apply` - применяет план в песочницу (никогда в настоящие конфиги); коды
  0/2/4/5/6 по `docs/specs/migrate-contract.md` §7; `--json` печатает
  `ApplyReport`/`VerifyReport`.
- `convert` - конвертирует план в черновик конфига Gearport (TOML, schema 11);
  единственная точка записи команды - `--out`.

### `gearport receiver`

Инспекция и отладочные превью приёмников.

```bat
gearport receiver slots [--json]
gearport receiver pair   --dry-run <bolt|unifying> [--address AA:BB:CC:DD:EE:FF] [--json]
gearport receiver unpair --dry-run <bolt|unifying> --slot N [--json]
```

- `slots` - слоты паринга приёмника: вместимость из `device-registry` и каждый
  слот с сохранённым именем; не пишет в устройство, но открывает приёмник для
  чтения регистров (на macOS требует Input Monitoring).
- `pair` / `unpair` - только `--dry-run` (обязательный флаг): печатают байты,
  которые живой поток паринга записал бы в приёмник, ничего не трогая (байты
  1:1 с энкодерами `openlogi-device`). Спеки: `docs/specs/receiver-slots.md`,
  `docs/specs/receiver-pairing-protocol.md`.

### `gearport diag`

Дымовые тесты записи по HID++ на живом устройстве (round-trip: прочитать,
записать малое значение дельты, считать обратно, восстановить):

| Команда | Что делает |
|---|---|
| `features` | все HID++-фичи активного устройства |
| `hidpp` | вызов одной фичи с сырыми параметрами |
| `controls` | репрограммируемые контроли (0x1b04); `--reset` |
| `battery` | сырой отчёт батареи (0x1004/0x1000/0x1F20) |
| `dpi` | чтение -> дельта -> чтение -> восстановление |
| `smartshift` | вкл/выкл с возвратом в исходное |
| `lighting` | сплошной цвет RGB-устройства |
| `wheel` | разрешение колеса (0x2121) |
| `pointer-speed` | масштабирование курсора (0x2205) |
| `onboard` | онборд-профили G-серии |
| `mouse-buttons` | слоты кнопок 0x8110 |
| `host-switch` | переключение хостов через агент (0x1814) |
| `legacy` | декодирование G710+ (`--fixture PATH`): только чтение `records.json` через продакшен-декодеры `gearport-legacy`, сверка с `expect.kind` |
| `sidetone` | sidetone гарнитуры (0x8300) |
| `zones` | поочерёдная засветка зон клавиатуры (0x8081) |

## Что нового (волны 19-22)

- **`gearport-guard` (WP20, волна 20)** - блокировка автоустановки софта
  производителя как данные: политики WU-драйверов, Device Metadata и
  `DenyDeviceIDs`; `apply`/`rollback` через абстрактный `RegistryBackend` -
  реальный реестр не читается и не пишется. Контракт:
  `docs/specs/vendor-autoinstall-block.md`; 10/10 тестов. Открытые Medium
  (волна 20-ревью): частичный журнал теряется при ошибке, `deny_device_ids`
  не кодируется в политику.
- **Камера/аудио** - `openlogi-camera` (`list_cameras` / `list_microphones` /
  `list_headsets`; микрофоны и гарнитуры - только Windows), секция
  `camera_audio` в `devices --json` с `SerialPolicy`-маской (волны 16-18),
  команды `gearport camera` (UVC-контролы) и `gearport snapshot` (кадр в PNG).
  Спеки: `docs/specs/camera-audio-cli.md`, `docs/specs/camera-audio-info.md`.
- **`diag legacy`** (волна 20, живой прогон в волне 22) - read-only обзор
  G710+ фикстур через продакшен-декодеры, без обращения к железу.
- **`receiver slots` и `pair`/`unpair --dry-run`** (волны 17-18) - слоты
  паринга и сухой предпросмотр пакетов Bolt/Unifying; байты 1:1 с
  энкодерами `openlogi-device`.
- **`migrate apply` в CLI** (волна 10) - применение плана в песочницу с
  внутренним `verify`; `convert` (волна 12) - черновик конфига schema 11.
- **Волна 22**: исправлен прямой запуск `openlogi-desktop.exe` (stack
  overflow - `build.rs` резервирует 8 МиБ стека); e2e-миграция на реальном
  LGS-плане (RC=0, 122 пункта, `docs/reports/e2e-migrate.log`); fmt/clippy
  дочищены для `gearport-migrate` и `cmd/receiver.rs`.

## Ограничения (актуально на 28.12.2026)

- Переименование неполное: `packaging/windows/OpenLogi.wxs` пакует
  `openlogi.exe`, `gearport.exe` в MSI не попадает; бинарь `openlogi` и
  имена крейтов не тронуты.
- `pair`/`unpair` - только dry-run: живой поток паринга принадлежит агенту.
- G710+ (`gearport-legacy`): декод, снимок/восстановление и запись в
  симулируемое устройство доступны; запись на живое устройство запрещена,
  пока `encode_*` не сверен байт-в-байт и нет USBPcap.
- Миграция пишет только в песочницу; `convert` даёт черновик конфига,
  не готовый профиль; `verify`/`rollback` в CLI-поверхности отсутствуют
  (контрактный двойник - `tools/sandbox_apply.py`).
- Гарнитуры/микрофоны в `camera_audio` - только Windows (`list_microphones` /
  `list_headsets` на прочих хостах пустые).
- Гейты: `fmt --all -- --check` - 33 блока расхождений (`gearport-guard` 13,
  `gearport-legacy` 9, `gearport-qa` 7, `openlogi-desktop` 2, `openlogi-core` 1,
  `openlogi-camera` 1); `clippy -p gearport-migrate -p openlogi-device`
  чистый (волна 22); `clippy -p openlogi-cli` - 3 ошибки `expect()` в
  `cmd/devices.rs` (вне зоны волн).
- `list` печатает серийник приёмника открытым текстом (находка `72h-H-w8`;
  маскируется только в логе `demo-dry-run`).
- `gearport-guard`: запись политики в реальный реестр не подключена.
- Второй вендор (`gearport-vendor-*`) не реализован, спека есть
  (`docs/specs/vendor-modularity.md`).

## Ссылки

Спекации (`docs/specs/`):

- `devinfo-contract.md`, `devinfo-extension.md` - JSON-контракт `devices`
- `migrate-contract.md` - контракт миграции (план, коды, схемы)
- `receiver-slots.md`, `receiver-pairing-protocol.md` - слоты и байты
  Bolt/Unifying, протокол паринга
- `g710-protocol.md`, `g710-hidpp10-ids.md`, `g710-write-plan.md`,
  `g710-usbpcap-plan.md` - протокол и запись G710+
- `ghub-settings-schema.md`, `lgs-settings.md`, `lgs-settings-sample.md` -
  источники миграции
- `camera-audio-cli.md`, `camera-audio-info.md` - камеры/микрофоны/гарнитуры
- `vendor-modularity.md`, `vendor-autoinstall-block.md` - вендорная граница
  и блокировка автоустановки
- `fixtures-replay.md` - формат фикстур и реплей
- `g502x-gshift-dpi.md`, `g502x-live-checklist.md` - G502 X: спецификация
  и живой чек-лист
- `legacy-devices.md`, `legacy-import-map.md` - legacy-устройства и
  маппинг импорта
- `ui-inspector-plan.md` - план UI-инспектора

Отчёты (`docs/reports/`):

- `72h-итог.md` - сводка по волнам 1-21: тесты, статусы WP, риски
- `acceptance.md` - критерии готовности против факта
- `GEARPORT-CODE-MAP.md` (в `docs/`) - карта кода v7
- `wave15-review.md` - `wave21-review.md` - ревью волн 15-21; волна 22
  фиксируется в отчётах `72h-*.md` этой волны
- `security-audit.md`, `privacy-readonly-review.md`, `autoinstall-review.md`,
  `privacy-audit-final.md`
- `cycle-log.md` - цикл отчётов по волнам
- `e2e-migrate.log`, `demo-dry-run.log` - логи живых прогонов

## Лицензия

Форк наследует двойную лицензию апстрима: MIT OR Apache-2.0
(`LICENSE-APACHE`, `LICENSE-MIT` в корне).