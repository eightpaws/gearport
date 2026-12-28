# Gearport

Нативный, локальный (без облака и телеметрии) клиент для периферии Logitech — форк
проекта `AprilNEA/OpenLogi` (`eightpaws/gearport`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`).

**Что это.** Gearport — рабочее имя форка: приложения для мышей, клавиатур и веб-камер
Logitech по протоколу HID++ (приёмники Logi Bolt / Unifying, Bluetooth, провод) и UVC:
переназначение кнопок, DPI, SmartShift, профили по приложениям, подсветка. Три процесса
в бандле: GUI (`openlogi-desktop`), демон (`openlogi-agent`), overlay (`openlogi-overlay`);
командный вход — бинарь `gearport`. Ядро и наземная часть - Rust (workspace-версия
0.9.0), конфиг — один TOML-файл. Имена крейтов `openlogi-*` сохранены осознанно
(переименование не входит в объём волн); отображаемое имя и пути — `Gearport`
(`APP_ID=org.gearport.gearport`, `~/.config/gearport`, старый `openlogi/` читается при
отсутствии нового). Имя `Logitech` в этом файле - только имя производителя устройств,
не бренд продукта.

Документация по устройству кода: `docs/GEARPORT-CODE-MAP.md` (карта крейтов, зон и
статусов волн).

## Сборка на Windows

Сборка и тесты - только через `D:\work\gearport\cargo-msvc.cmd`: обёртка, которая
загружает окружение MSVC (`VsDevCmd.bat`, amd64), фиксирует тулчейн
`stable-x86_64-pc-windows-msvc` и вызывает `cargo %*` из переданных аргументов.
В файле в репозитории каталог жёстко зашит (`cd /d D:\work\gearport`); для сборок из
своего worktree запускать из каталога worktree (в текущей рабочей копии на этой машине
переход не выполняется).

Типичные команды (из каталога репозитория или его worktree):

```bat
D:\work\gearport\cargo-msvc.cmd build --bin gearport -p openlogi-cli
D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli
D:\work\gearport\cargo-msvc.cmd check -p openlogi-core
D:\work\gearport\cargo-msvc.cmd run -p openlogi-desktop
```

Без ЖД-железа GUI запускается на мок-агенте:
`cargo-msvc.cmd run -p openlogi-agent --bin openlogi-agent-mock` (скриптованный
инвентарь на том же IPC-сокете, продакшен-путь не затрагивается).

## Команды: `gearport`

Бинарь `gearport` (`crates/openlogi-cli`, `[[bin]] name = "gearport"`) - тот же
командный набор, что и `openlogi`. Ниже - четыре команды рабочего контура; полный
список - `gearport --help`.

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
`--redact-serial` заменяет их на `<redacted>`.

Секция `camera_audio` (`cameras` / `microphones` / `headsets`) маскируется по
`SerialPolicy`: `--json` по умолчанию скрывает приватные поля, `--include-private` /
`--redact-serial` - явный выбор. Контракт: `docs/specs/devinfo-contract.md`,
расширение (волна 16): `docs/specs/camera-audio-cli.md`.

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

- `detect` - Только чтение: какие источники G HUB / LGS установлены.
- `plan` - read-only план миграции (JSON, контракт §3).
- `apply` - применяет план в песочницу (никогда в настоящие конфиги); коды
  0/2/4/5/6 по `docs/specs/migrate-contract.md` §7; `--json` печатает
  `ApplyReport`/`VerifyReport`.
- `convert` - Конвертирует план в черновик конфига Gearport (TOML, schema 11);
  единственная точка записи команды - `--out`.

### `gearport receiver`

Инспекция и отладочные превью приёмников.

```bat
gearport receiver slots [--json]
gearport receiver pair   --dry-run <bolt|unifying> [--address AA:BB:CC:DD:EE:FF] [--json]
gearport receiver unpair --dry-run <bolt|unifying> --slot N [--json]
```

- `slots` - слоты паринга приёмника: вместимость из `device-registry` и каждый
  слот с сохранённым именем; не пишет в устройство.
- `pair` / `unpair` - только `--dry-run`: печатают байты, которые живой поток
  паринга записал бы в приёмник, ничего не трогая (байты 1:1 с энкодерами
  `openlogi-device`). Спека: `docs/specs/receiver-slots.md`.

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
| `sidetone` | sidetone гарнитуры (0x8300) |
| `zones` | поочерёдная засветка зон клавиатуры (0x8081) |

## Ограничения 0.1

- Переименование неполное: крейты, бинарь `openlogi`, `packaging/windows/OpenLogi.wxs`
  (`openlogi.exe` в MSI) и URL обновлений не тронуты; `gearport.exe` в MSI не
  попадает.
- `pair`/`unpair` - только dry-run: живой поток паринга принадлежит агенту.
- G710+ (legacy):`gearport-legacy` умеет сухую сессию с откатом; запись на живое
  устройство запрещена, пока `encode_*` не сверен байт-в-байт и нет USBPcap.
- Миграция пишет только в песочницу; `convert` даёт черновик конфига,
  не готовый профиль.
- Гарнитуры/микрофоны в `camera_audio` - только Windows (`list_microphones` /
  `list_headsets` на прочих хостах пустые).
- Известные находки без волнового закрытия: `fmt`/`clippy`-гейты красные
  (пред-существующий борг), сбойный откат песочницы молчит на диске,
  `privacy-readonly-review` - 3 открытых риска.
- Второй вендор (`gearport-vendor-*`) не реализован, спека есть
  (`docs/specs/vendor-modularity.md`).

## Ссылки

Спекации (`docs/specs/`):

- `devinfo-contract.md`, `devinfo-extension.md` - JSON-контракт `devices`
- `migrate-contract.md` - контракт миграции (план, коды, схемы)
- `receiver-slots.md` - слоты и байты Bolt/Unifying
- `g710-protocol.md`, `g710-hidpp10-ids.md`, `g710-write-plan.md`,
  `g710-usbpcap-plan.md` - протокол и запись G710+
- `ghub-settings-schema.md`, `lgs-settings.md`, `lgs-settings-sample.md` - источники
  миграции
- `camera-audio-cli.md`, `camera-audio-info.md` - камеры/микрофоны/гарнитуры
- `vendor-modularity.md`, `vendor-autoinstall-block.md` - вендорная граница
- `fixtures-replay.md` - формат фикстур и реплей

Отчёты (`docs/reports/`):

- `72h-итог.md` - сводка волн 1-17: тесты, статусы WP, риски
- `acceptance.md` - критерии готовности против факта
- `GEARPORT-CODE-MAP.md` (в `docs/`) - карта кода v6
- `wave15-review.md`, `wave16-review.md`, `wave17-review.md` - ревью волн
- `security-audit.md`, `privacy-readonly-review.md`, `autoinstall-review.md`
- `cycle-log.md` - цикл отчётов по волнам

## Лицензия

Форк наследует двойную лицензию апстрима: MIT OR Apache-2.0
(`LICENSE-APACHE`, `LICENSE-MIT` в корне).