# Gearport

Нативный, локальный (без облака и телеметрии) клиент для периферии Logitech - форк
проекта `AprilNEA/OpenLogi` (`eightpaws/gearport`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`).

**Что это.** Gearport - рабочее имя форка: приложения для мышей, клавиатур и веб-камер
Logitech по протоколу HID++ (приёмники Logi Bolt / Unifying, Bluetooth, провод) и UVC:
переназначение кнопок, DPI, SmartShift, профили по приложениям, подсветка. Три процесса
в бандле: GUI (`openlogi-desktop`), демон (`openlogi-agent`), overlay (`openlogi-overlay`);
командный вход - бинарь `gearport`. Ядро и инструменты - Rust (workspace-версия
`0.9.0`; рабочее имя релиза - 0.1), конфиг - один TOML-файл. Имена крейтов `openlogi-*`
сохранены осознанно (переименование не входит в объём волн); отображаемое имя и пути -
`Gearport` (`APP_ID=org.gearport.gearport`, `~/.config/gearport`, старый `openlogi/`
читается при отсутствии нового). Имя `Logitech` в этом файле - только имя производителя
устройств, не бренд продукта.

Документация по устройству кода: `docs/GEARPORT-CODE-MAP.md` (карта крейтов, зон и
статусов волн).

## 0.1 - быстрый запуск из `dist`

`dist\` собран через `scripts\build-release.cmd` и содержит два артефакта плюс
`MANIFEST.txt` (коммит, версия, инструменты, размер и SHA-256 каждого бинаря):

- `dist\gearport.exe` - CLI: инвентарь, приёмники, диагностика, миграция, G710+.
  Работает автономно, без агента (прямой доступ к железу).
- `dist\openlogi-desktop.exe` - GUI (единый список устройств, read-only инспектор,
  мастер импорта). Окно открывается и без агента; за живым инвентарем он стоит
  пустой, пока не запущен `openlogi-agent.exe` (GUI ищет его рядом с собой).

Быстрый старт:

```bat
:: CLI: инвентарь, приёмники, миграция - железо напрямую, агент не нужен
dist\gearport.exe devices
dist\gearport.exe devices --json
dist\gearport.exe receiver slots --json
dist\gearport.exe migrate detect

:: GUI: агент должен быть запущен и слышен по IPC
:: (скопируйте openlogi-agent.exe из target\release рядом с GUI,
:: - либо соберите: D:\work\gearport\cargo-msvc.cmd build --release -p openlogi-agent)
dist\openlogi-desktop.exe
```

Без подключенного железа GUI запускается на мок-агенте:
`D:\work\gearport\cargo-msvc.cmd run -p openlogi-agent --bin openlogi-agent-mock`
(скриптованный инвентарь на том же IPC-сокете, продакшен-путь не затрагивается).

Полный отчёт о сборке 0.1 - [`docs/reports/0.1-release.md`](docs/reports/0.1-release.md):
артефакты и SHA-256, тесты (2140 passed), матрица железа, гейты, открытые пункты.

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
D:\work\gearport\cargo-msvc.cmd build --release -p openlogi-cli -p openlogi-desktop
D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli
D:\work\gearport\cargo-msvc.cmd check -p openlogi-core
D:\work\gearport\cargo-msvc.cmd run -p openlogi-desktop
```

Релизные бинарники и `dist\` со сводным манифестом кладёт `scripts\build-release.cmd`
(сборка `--release`, staging в `dist\`, дымовой тест `openlogi-desktop.exe`,
`MANIFEST.txt` с размерами и SHA-256).

## Команды: `gearport`

Бинарь `gearport` (`crates/openlogi-cli`, `[[bin]] name = "gearport"`) - тот же
командный набор, что и `openlogi` (крейт `openlogi` - тонкий вход, вызывающий
`openlogi_cli::run`). Ниже - команды рабочего контура 0.1; полный список -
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

### `gearport receiver`

Инспекция и отладочные превью приёмников.

```bat
gearport receiver slots [--json]
gearport receiver pair   --dry-run <bolt|unifying> [--address AA:BB:CC:DD:EE:FF] [--json]
gearport receiver unpair --dry-run <bolt|unifying> --slot N [--json]
```

- `slots` - слоты паринга приёмника; не пишет в устройство, но открывает приёмник
  для чтения регистров (на macOS требует Input Monitoring). Живой 0xB5-прогон
  на этом хосте блокируется `lghub_agent` (известный конфликт,
  `docs/reports/hw-matrix-status.md` §4).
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
| `legacy` | декодирование G710+ (`--fixture PATH`): только чтение `records.json` через продакшен-декодеры `gearport-legacy` |
| `sidetone` | sidetone гарнитуры (0x8300) |
| `zones` | поочерёдная засветка зон клавиатуры (0x8081) |

### `gearport migrate`

Миграция настроек из Logitech G HUB / Logitech Gaming Software в формат
Gearport. Реальные конфиг-каталоги не трогаются никогда: `apply` пишет только
в песочницу.

```bat
gearport migrate detect [--source ghub|lgs|both] [--json]
gearport migrate plan   [--source ghub|lgs] [--db ПУТЬ] [--json]
gearport migrate apply  --plan ПЛАН.json --sandbox КАТАЛОГ [--max-age Ч] [--force] [--json]
gearport migrate verify --sandbox КАТАЛОГ [--json]
gearport migrate rollback --sandbox КАТАЛОГ [--json]
gearport migrate convert [--db ПУТЬ] --out ДРАФТ.toml [--force] [--json]
```

- `detect` - только чтение: какие источники G HUB / LGS установлены; код 2,
  если нет ни одного источника.
- `plan` - read-only план миграции (JSON, контракт §3); `--source` - один
  источник на план (`ghub` по умолчанию, `lgs`).
- `apply` - применяет план в песочницу (никогда в настоящие конфиги); коды
  0/2/4/5/6 по `docs/specs/migrate-contract.md` §7; `--json` печатает
  `ApplyReport` c внутренним `verify`.
- `verify` / `rollback` - проверка песочницы по хэшам (§1.4) и откат по
  журналу `.gearport/manifest.json` (§1.5); код 6 - ошибка `verify`/`rollback`.
- `convert` - конвертирует план в черновик конфига Gearport (TOML, schema 11);
  единственная точка записи команды - `--out`.

### `gearport g710`

Живое управление G710+ (046d:c24d) по сырому HID-каналу: чтение, запись
с бэкапом и откатом. Класс `gearport-legacy` при этом не вызывается напрямую
из CLI - запись идёт через сессию с верификацией и `--yes`-гейтом.

```bat
gearport g710 status [--json]
gearport g710 backup
gearport g710 leds        0x30 --yes
gearport g710 backlight   128 --yes
gearport g710 game-mode   on|off --yes
gearport g710 profile     1|2|3 --yes
gearport g710 remap       0x003a 0x003b ... --yes
```

- `status` - состояние M1-M3/M-R LED, подсветки и игрового режима; текст или
  `--json` (сырые кадры + `notes`: например, `game mode: not read` - честный
  `null`, кадр 8 байт вместо ожидаемых 7). Чтение, подтверждения не требует.
- `backup` - печать pre-state, который взяла бы пишущая сессия; тоже чтение.
- `leds` / `backlight` / `game-mode` / `profile` / `remap` - запись: каждая
  команда отказывается без явного `--yes` (гейт до открытия дескриптора),
  выполняется с бэкапом, верификацией и откатом при расхождении.
  `remap` - таблица G-клавиш: две байта (16-битные) на каждую клавишу
  (`docs/specs/g710-hidpp10-ids.md`, строка 6).

Подробный отчёт живого прогона: `docs/reports/0.1-g710-cli.md`,
`docs/reports/hw-g710-verify.md`.

## Импорт в песочницу (0.1)

Два пути, одна библиотека `gearport-migrate`:

- **CLI** (`gearport migrate`, см. выше): `detect` -> `plan` ->
  `apply --sandbox КАТАЛОГ` -> `verify` -> `rollback`. Запись только в
  песочницу; `.gearport/manifest.json` - журнал отката с хэшами.
- **GUI** (`dist\openlogi-desktop.exe`, кнопка `Import` в шапке Home):
  мастер импорта (`windows/import_wizard.rs`) - выбор источника (G HUB /
  LGS), предпросмотр плана, папка песочницы (по умолчанию
  `%TEMP%\gearport-migrate-<pid>`), кнопки `Apply` / `Verify` / `Rollback`
  со строкой статуса и кодами 0/2/4/5/6. Все операции идут через IPC
  (`Agent::run_migrate`, ПРОТОКОЛ 48), рендер не трогает ни shell, ни HID.
  Ограничения мастера: `--force` всегда `false`; план строится заново из
  источника; подробности - `docs/reports/0.1-ui-import.md`.

E2E-прогон на реальном LGS-плане: `docs/reports/e2e-migrate.log`
(RC=0, 122 пункта).

## UI 0.1

Экраны 0.1 (план §9) и их статус (сводка в `docs/reports/0.1-release.md` §5):

| Экран | Статус |
|---|---|
| Единый сгруппированный список устройств (`app/home/unified.rs`) | готов |
| Read-only инспектор (`features/inspector.rs`) | готов |
| Мастер импорта (`windows/import_wizard.rs`) | готов |
| Панель G710+ (LED/игровой режим) | нет (0.2) |

Скриншоты: [`docs/reports/ui-0.1-main.png`](docs/reports/ui-0.1-main.png) -
главное окно, снято `scripts/capture-ui.ps1` (отчёт
[`docs/reports/ui-screenshot.md`](docs/reports/ui-screenshot.md)). Полный
чек-лист съёмки (`ui-0.1-*.png`) - [`docs/reports/ui-acceptance-checklist.md`](docs/reports/ui-acceptance-checklist.md).

## Ограничения (актуально на 0.1, 28.12.2026)

По [`0.1-release.md`](docs/reports/0.1-release.md) §6 и матрице железа §4:

- Переименование неполное: `packaging/windows/OpenLogi.wxs` пакует
  `gearport.exe`, но бинарь `openlogi` и имена крейтов не тронуты;
  MSI-инсталлер не собран (нет WiX на ПК) - альтернатива: `gearport-0.1.zip`
  (`dist\`, с сайдекаром `.sha256`).
- `dist\` застейжен под более старый коммит, чем HEAD ветки приёмки;
  пересборка под актуальный HEAD - ручной шаг (`scripts\build-release.cmd`
  + дымовой прогон).
- `dist\` содержит только `gearport.exe` и `openlogi-desktop.exe`;
  `openlogi-agent.exe` в `dist\` нет - для живого инвентаря в GUI нужен
  агент, запущенный отдельно.
- `pair`/`unpair` - только `--dry-run`: живой поток паринга принадлежит
  агенту (0.2).
- G710+: чтение живое; запись фич 6/8 верифицируется с оговорками, запись
  фичи 9 (remap) не верифицируема по read-back - USBPcap-эталон обязателен
  до продакшна; запись в UI не реализована.
- Чек-лист G502 X (`docs/specs/g502x-live-checklist.md` §8) - 0/8: мышь в
  спячке, `lghub_agent` держит ресивер; ручной шаг владельца.
- Mиграция пишет только в песочницу; `convert` даёт черновик конфига,
  не готовый профиль.
- Гарнитуры/микрофоны в `camera_audio` - только Windows.
- Приватность (по `0.1-security-status.md`): F8 (`redact_home` - `HOME` не
  задан на Windows) и F9 (ключи `config.toml` с серийником) открыты;
  `list` печатает серийник приёмника открытым текстом (F15).
- `gearport-guard`: запись политики в реальный реестр не подключена.
- Гейты на HEAD приёмки: `fmt --all -- --check` красный (44 блока),
  `clippy -p openlogi-desktop` - 11 ошибок; на крейтах приёмки 0.1
  (`openlogi-core`, `gearport-qa`, `gearport-migrate`, `gearport-legacy`,
  `openlogi-cli`, `openlogi-camera`, `openlogi-device`, `gearport-guard`) -
  2140 тестов, 0 failed, `clippy` чистый.
- Второй вендор (`gearport-vendor-*`) не реализован, спека есть
  (`docs/specs/vendor-modularity.md`).

## Ссылки

- [`docs/reports/0.1-release.md`](docs/reports/0.1-release.md) - отчёт
  0.1: артефакты, тесты, матрица железа, гейты, открытые пункты.
- Скриншоты и чек-лист UI 0.1: [`docs/reports/ui-screenshot.md`](docs/reports/ui-screenshot.md),
  [`docs/reports/ui-0.1-main.png`](docs/reports/ui-0.1-main.png),
  [`docs/reports/ui-acceptance-checklist.md`](docs/reports/ui-acceptance-checklist.md).
- [`docs/GEARPORT-CODE-MAP.md`](docs/GEARPORT-CODE-MAP.md) - карта кода;
  [`docs/reports/acceptance.md`](docs/reports/acceptance.md) - критерии
  готовности против факта.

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

Отчёты и логи (`docs/reports/`):

- `0.1-release.md` - отчёт 0.1; `acceptance.md` - критерии готовности
- `0.1-g710-cli.md`, `hw-g710-verify.md`, `hw-g710-write.md` - G710+
  живой прогон и запись
- `e2e-migrate.log`, `demo-dry-run.log` - логи живых прогонов
- `hw-matrix-status.md` - матрица железа
- `security-audit.md`, `privacy-readonly-review.md`, `autoinstall-review.md`,
  `privacy-audit-final.md`, `0.1-security-status.md` - безопасность и
  приватность

## Лицензия

Форк наследует двойную лицензию апстрима: MIT OR Apache-2.0
(`LICENSE-APACHE`, `LICENSE-MIT` в корне).