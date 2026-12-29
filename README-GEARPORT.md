# Gearport

Нативный, локальный (без облака и телеметрии) клиент для периферии Logitech - форк
проекта `AprilNEA/OpenLogi` (`eightpaws/gearport`, апстрим-коммит
`fe60c43f43e3d7491cd66a0e212705ffca797fa4`).

**Что это.** Gearport - рабочее имя форка: приложения для мышей, клавиатур и веб-камер
Logitech по протоколу HID++ (приёмники Logi Bolt / Unifying, Bluetooth, провод) и UVC:
переназначение кнопок, DPI, SmartShift, профили по приложениям, подсветка. Три процесса
в бандле: GUI (`openlogi-desktop`), демон (`openlogi-agent`), overlay (`openlogi-overlay`);
командный вход - бинарь `gearport`. Ядро и инструменты - Rust (workspace-версия
`0.9.0`; рабочее имя релиза - 0.4-alpha), конфиг - один TOML-файл.
Имена крейтов `openlogi-*`
сохранены осознанно (переименование не входит в объём волн); отображаемое имя и пути -
`Gearport` (`APP_ID=org.gearport.gearport`, `~/.config/gearport`, старый `openlogi/`
читается при отсутствии нового). Имя `Logitech` в этом файле - только имя производителя
устройств, не бренд продукта.

Документация по устройству кода: `docs/GEARPORT-CODE-MAP.md` (карта крейтов, зон и
статусов волн).

## 0.4-alpha - что нового

Рабочее имя релиза - 0.4-alpha (версия в `Cargo.toml` - `0.9.0`, как и
для 0.2/0.2.1/0.3). Итоги волн 44-45; состав закреплён в
[`docs/reports/0.4-progress.md`](docs/reports/0.4-progress.md),
секции - [`[0.4.0-alpha]` в `CHANGELOG.md`](CHANGELOG.md).

- **`advice`: `--topic`, слово-поиск, JSON v2.** `--topic <TEMA>` -
  фильтр по теме (с запросом и отдельно); слово-поиск: пункт
  печатается, если содержит все слова запроса, `hits` - найденные
  слова; JSON-схема v2: `question`/`answer` вместо `q`/`a`,
  `matched_devices`, `topic_filter`, `query`-эхо
  ([`0.4-advice-cli.md`](docs/reports/0.4-advice-cli.md), `d87331ab`).
- **Logi Options+ синтетика.** Фикстура
  `crates/gearport-migrate/tests/fixtures/optionsplus/` (`cfg.json` +
  `profiles\`) в схеме, которую адаптер реально читает (SQLite не
  участвует; тест доказывает read-only); 5 интеграционных тестов
  ([`0.4-optionsplus-synthetic.md`](docs/reports/0.4-optionsplus-synthetic.md),
  `2982b1ce`).
- **Инспектор: категория/семейство/подтверждение.** Строки «Категория»,
  «Семейство», «Подтверждение» из `category::detect`
  (`openlogi-device-registry`): Litra - «Подтверждено, HID++ 0x1990
  Illumination», MX Creative Keypad - «Только план, dry-run», не
  опознанная пара - «Нет вердикта» ([`0.4-ui-light-keypad.md`](docs/reports/0.4-ui-light-keypad.md),
  `7b421a8b`).
- **Локали.** 8 новых ключей (`inspector.*`, `category_light`,
  `category_keypad`, `family`, `confirmation_illumination`,
  `confirmation_dry_run`, `no_verdict`, …) во всех 24 каталогах
  `openlogi-ui/locales/`: `ru` переведён, остальные - английские до
  Crowdin; parity-тест зелёный.
- **Linux `check`.** 13 крейтов рабочего контура (включая Linux-ветки
  `hook`/`inject`/`hid`) проходят `--target x86_64-unknown-linux-gnu`
  чисто; полный `--workspace` блокируют `ring` (кросс-`gcc`) и
  `v4l2-sys-mit` (`libclang`) - ресурс хоста, не код
  ([`0.4-linux-build.md`](docs/reports/0.4-linux-build.md), `b9c73f95`).
- **ARM64 `check`.** Установлен таргет `aarch64-pc-windows-msvc`
  (явный `--toolchain`); 19 крейтов без `ring`-цепочек проходят
  `check` чисто; `ring`-крейтам нужен ARM64-компилятор (VS/LLVM)
  ([`0.4-arm64-check.md`](docs/reports/0.4-arm64-check.md), `26dd969f`).
- **Гейты.** `fmt --all -- --check` - exit 0; `clippy --all-targets
  -- -D warnings` - 7 крейтов зоны, 0 предупреждений
  ([`0.4-gates.md`](docs/reports/0.4-gates.md), `300063f9`).
- **Docs.** `README-GEARPORT.md`, `docs/USAGE.md`,
  `docs/CONFIGURATION.md` актуализированы (`e68d4622`); сводка со
  ссылками - [`0.4-progress.md`](docs/reports/0.4-progress.md).

Артефакт и тег 0.4-alpha не создавались: по образцу 0.3-alpha
они выходят отдельной волной сборки из хеда волны (`8f9c3e54` - хед
волны 44).

## 0.3-alpha - что нового

Рабочее имя релиза - 0.3-alpha (версия в `Cargo.toml` - `0.9.0`, как и для
0.2/0.2.1). Итоги волн 36-43; полный состав, артефакты и ограничения -
[`docs/reports/0.3-release.md`](docs/reports/0.3-release.md), критерии
готовности - [`docs/reports/acceptance-0.3.md`](docs/reports/acceptance-0.3.md).

- **Legacy-каркас G110/G500/G600/G602/G700.** Крейт `gearport-legacy`:
  `detect`/`parse` через таблицы идентичностей; подтверждён только
  G600, на неизвестных кадрах - отказ (`LegacyError::UnconfirmedDevice`),
  досье доказательств `evidence()`.
- **Litra: detect + `light` CLI.** `046d:c900/c901`, HID++ `0x1990` +
  raw-фолбэк; `gearport light list/detect/status/on/off/brightness/
  temperature`, `light detect` - read-only вердикт по таблицам
  `openlogi-device-registry` (включая `dry-run`-категорию MX Creative
  Keypad `046d:c354`).
- **Keypad: detect + категория.** `category::detect` по таблицам
  `KEYPADS`, строка `kind: numpad` в инвентаре и `devices --json`.
- **Советы 20+ и `advice` CLI.** Все шесть файлов `gearport-advice`
  по 20+ ответов; команда `advice` (видимый алиас `help`),
  `--json`, `--include-private` / `--redact-serial`.
- **UI: секции «Light» и «Keypad»** в едином списке устройств
  (собственные секции вместо фолбэков), тесты инспектора Litra/Keypad.
- **WP9: остаток.** #2915 закрыт рантайм-детектом `host_arch()`;
  шесть issue - открыты (железо/апстрим),
  [`0.3-wp9-remain.md`](docs/reports/0.3-wp9-remain.md).
- **CI: `windows-x64.yml`** - автономный Windows x64-гейт
  ([`0.3-arm64-ci.md`](docs/reports/0.3-arm64-ci.md)); сценарий
  проверки `guard` на чистой ВМ готов
  (`scripts/guard-vm-check.ps1`,
  [`0.3-guard-vm-scenario.md`](docs/reports/0.3-guard-vm-scenario.md)).
- **Fix `light detect` (волна 42, H-1).** `--vid`/`--pid` принимают
  `0x`-префикс и десятичные USB-ids, не только чистый hex (`14b500ac`);
  тест парсера переведён на `expect_err`, `clippy -p openlogi-cli`
  чист (`821c60fa`).
- **Тег `0.3-alpha`** - аннотированный, указывает на `2e521ac5`
  (тэггер `Anton`, 29.12.2026 14:59:27 +0300, сообщение «Gearport 0.3
  alpha final: legacy skeleton, Litra/Keypad detect, advice 20+/CLI,
  light --confirm gate, docs/UI shots»). Полный локальный реестр
  (`git tag -l`): `0.1` (`f550f527`), `0.2` (`fa1ee02d`), `0.2.1`
  (`7482ef8f`), `0.3-alpha` (`2e521ac5`) плюс 79 апстримных `v*`-тегов.
- **Артефакт `dist\gearport-0.3.0-alpha.zip`** собран 29.12.2026
  14:20:22 из коммита `14b500ac` (MANIFEST): 35 254 656 байт,
  SHA-256 `1D9BC0D38253D02D826346B9042EDDD7EDE646F7A55AD939081F6
  CD4133DA091` (пересверено `sha256sum`, сайдкар `.sha256` совпадает;
  [`0.3-release-verify.md`](docs/reports/0.3-release-verify.md)).
  **Артефакт и тег - разные деревья:** в зипе нет `light plan`/
  `describe` и `--confirm`-гейта записи света (они въехали в
  `1b0985db` 14:33, после сборки; справка гейта исправлена в
  `1210c1db` 14:44), а тег ведёт на хед волны 43. Для записи света
  нужна сборка из хеда тега `0.3-alpha`, не из зипа.

Быстрый старт 0.3-alpha (из `dist\`, артефакт `gearport-0.3.0-alpha.zip`):

```bat
dist\gearport.exe light list
dist\gearport.exe light detect --vid 046d --pid c900
dist\gearport.exe advice g502x --json
dist\gearport.exe guard status
```

Внимание: в этом артефакте запись света (`light on/off/brightness/
temperature`) идёт без `--confirm`-гейта - гейт и `light plan`/
`describe` в него не попали (сборка `14b500ac`, 14:20, позже -
`1b0985db`). Чтение (`list`, `detect`, `status`) - безопасно.

## 0.4 - состояние команд (после 0.3-alpha)

0.4-alpha - итог волн 44-45: документационная фиксация состояния
командного контура (`0.4-progress.md`, волна 44/w7) плюс три
кодовых изменения той же волны: `advice --topic`/слово-поиск/JSON
v2 (`d87331ab`), фикстура и тесты Logi Options+ (`2982b1ce`),
инспектор «Категория/Семейство/Подтверждение» (`7b421a8b`).
Быстрый старт 0.4-alpha (сборка из хеда волны):

```bat
cargo-msvc.cmd build -p openlogi-cli
target\debug\gearport.exe advice g502x --topic battery --json
target\debug\gearport.exe advice --topic battery
```

Четыре поверхности контура (сверены с `crates/openlogi-cli/src/cmd.rs`
на хеде `2e521ac5` = тег `0.3-alpha`, с поправками волны 44):

- **`advice` (темы).** Каноническое имя команды - `advice`, видимый
  алиас - `help`. ЗАПРОС - имя устройства (`g502x`, `g710`, `c547`,
  `c310`, `mic-c310`, `common`), USB-пара `vid:pid` или слова
  запроса; `--topic` сужает выдачу по теме (с запросом и само по
  себе); слово-поиск оставляет пункты, несущие все слова; `--json` -
  схема v2 (`schema_version: 2`, `query`, `count`,
  `matched_devices`, `private_suppressed`, `topic_filter`,
  `items[]` с `device`, `matches`, `topic`, `question`, `answer`,
  `steps`, `source`, `updated`, `hits`).
- **`light --confirm`.** Запись света (`on`/`off`/`brightness`/
  `temperature`) - только с `--confirm`; без флага - dry-run план
  (`light plan`, алиас `describe`), байты не уходят. Справка `--help`
  исправлена в волне 43 (`1210c1db`), гейт покрыт тестами.
  Ограничение прежнее: на живом Litra запись не подтверждена
  (нет USB-захвата, `docs/USAGE.md`).
- **`legacy`.** Две поверхности: `openlogi diag legacy --fixture
  PATH` - read-only декодирование записи G710+ продакшен-декодерами
  `gearport-legacy`; `gearport g710 status/backup/leds/backlight/
  game-mode/profile/remap` - живая запись с `--yes`, верификацией и
  откатом там, где прошивка подтверждает запись (feature 8
  backlight - без read-back, кэш хоста - источник истины).
  Статус таблиц (`docs/specs/legacy-0.3.md`): подтверждён G600
  (id и длины профилей), G110/G500 - не подтверждены, G602 - только
  ресивер, G700 - `[hypothesis]`; неизвестный кадр - отказ
  `LegacyError::UnconfirmedDevice`.
- **`guard`.** `status` - только чтение; `apply`/`rollback` - dry-run
  по умолчанию, запись в `HKLM\...` и журнал - только с `--confirm`.
  Журнал версионирован (поле `version`, формат зафиксирован в
  0.2.1): журнал иной версии отклоняется, а не принимается молча.
  `--deny 0x046d` (само Logitech) отклоняется.

Следующий артефакт должен собираться из хеда тега `0.3-alpha`
(`2e521ac5`) или позднее: выпущенный зип (`14b500ac`) не содержит
гейт записи света и `light plan`.

## 0.2.1 - что нового

Точечный выпуск 0.2 (версия в `Cargo.toml` - `0.9.0`, как и для 0.2):

- `guard`: журнал политик (`guard-journal.json`) версионирован - поле
  `version`, формат журнала зафиксирован.
- `mic`: `--json` для `mic list` - в объёме 0.2.1; на хед `fa1ee02d`
  вывод только текстовый (пункт заведён на волну сборки).
- `receiver slots`: подсказка о свободных слотах - в объём 0.2.1 (на
  хед `fa1ee02d` не выводится; пункт заведён на волну сборки).
- UI советов: поиск по вкомпилированной базе `gearport-advice`
  (карточки с точным и подстрочным совпадением).
- Legacy 0.3: старт поддержки G110/G500/G600/G602/G700 - каркас
  `gearport-legacy` (detect/parse G600), фикстуры,
  `docs/specs/legacy-0.3.md`.

Состав, ссылки на отчёты и ограничения -
[`docs/reports/0.2.1-release.md`](docs/reports/0.2.1-release.md).
Артефакты 0.2.1 собираются отдельной волной; плейсхолдеры в отчёте
заполняются после фактической сборки.

## 0.2 - запуск из `dist`

`dist\` собран скриптом `scripts\build-release.cmd` и содержит четыре бинаря
(`gearport.exe`, `openlogi-agent.exe`, `openlogi-desktop.exe`,
`openlogi-overlay.exe`), `MANIFEST.txt` (коммит, версия, размеры и SHA-256,
без имён хостов и путей пользователя) и `gearport-0.2.0.zip` с сайдкаром.
Состав и хеши - [`docs/reports/0.2-release.md`](docs/reports/0.2-release.md).

Быстрый старт:

```bat
:: инвентарь и приёмник - железо напрямую, агент не нужен
dist\gearport.exe devices
dist\gearport.exe devices --json
dist\gearport.exe receiver slots --json

:: новые команды 0.2
dist\gearport.exe guard status             :: политика антиавтоустановки (чтение)
dist\gearport.exe battery health           :: здоровье батареи (из инвентаря агента)
dist\gearport.exe help g502x               :: советы по устройствам (вкомпилированная база)
dist\gearport.exe mic list                 :: эндпоинты захвата (микрофоны)

:: живой паринг (только с --confirm; без --dry-run и --confirm - отказ)
dist\gearport.exe receiver pair unifying --confirm
dist\gearport.exe receiver unpair bolt --slot N --confirm

:: живой путь миграции: рабочий каталог, бэкап + атомарная запись + верификация
dist\gearport.exe migrate live --plan ПЛАН.json --dir КАТАЛОГ --confirm

:: GUI: агент должен быть запущен и слышен по IPC
dist\openlogi-desktop.exe
```

Без подключенного железа GUI запускается на мок-агенте:
`cargo-msvc.cmd run -p openlogi-agent --bin openlogi-agent-mock`
(скриптованный инвентарь на том же IPC-сокете, продакшен-путь не затрагивается).

Полный отчёт о сборке 0.2 - [`docs/reports/0.2-release.md`](docs/reports/0.2-release.md);
критерии готовности против факта - [`docs/reports/acceptance-0.2.md`](docs/reports/acceptance-0.2.md).

## 0.1 - быстрый запуск из `dist` (историческая справка)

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
:: - либо соберите: cargo-msvc.cmd build --release -p openlogi-agent)
dist\openlogi-desktop.exe
```

Без подключенного железа GUI запускается на мок-агенте:
`cargo-msvc.cmd run -p openlogi-agent --bin openlogi-agent-mock`
(скриптованный инвентарь на том же IPC-сокете, продакшен-путь не затрагивается).

Полный отчёт о сборке 0.1 - [`docs/reports/0.1-release.md`](docs/reports/0.1-release.md):
артефакты и SHA-256, тесты (2140 passed), матрица железа, гейты, открытые пункты.

## Сборка на Windows

Сборка и тесты - только через `cargo-msvc.cmd`: обёртка, которая
загружает окружение MSVC (`VsDevCmd.bat`, amd64), фиксирует тулчейн
`stable-x86_64-pc-windows-msvc` и вызывает `cargo %*` из переданных аргументов.
Файл, закоммиченный в репозиторий, содержит `cd /d D:\work\gearport`; файл, который
фактически лежит по этому пути на этой машине, - без этой строки, поэтому сборка
идёт из текущего каталога вызова. Перед сборкой из своего worktree сверься:

```bat
cargo-msvc.cmd locate-project --workspace
```

Ответ должен указывать на `Cargo.toml` твоего worktree.

Типичные команды (из каталога репозитория или его worktree):

```bat
cargo-msvc.cmd build --release -p openlogi-cli -p openlogi-desktop
cargo-msvc.cmd test -p openlogi-cli
cargo-msvc.cmd check -p openlogi-core
cargo-msvc.cmd run -p openlogi-desktop
```

Релизные бинарники и `dist\` со сводным манифестом кладёт `scripts\build-release.cmd`
(сборка `--release`, staging в `dist\`, дымовой тест `openlogi-desktop.exe`,
`MANIFEST.txt` с размерами и SHA-256).

## Команды: `gearport`

Бинарь `gearport` (`crates/openlogi-cli`, `[[bin]] name = "gearport"`) - тот же
командный набор, что и `openlogi` (крейт `openlogi` - тонкий вход, вызывающий
`openlogi_cli::run`). Ниже - команды рабочего контура 0.2-0.3 (сверены с
`crates/openlogi-cli/src/cmd.rs`: `devices`, `receiver`, `diag`, `migrate`,
`g710`, `light`, `guard`, `battery`, `mic`, `advice`/`help` и др.); полный
список - `gearport --help`.

### `gearport devices`

Read-only инспектор железа: приёмники, спаренные устройства, автономные устройства и
UVC-камеры одной строкой на устройство (категория, имя, `vid:pid`,
онлайн, батарея, заявленные возможности; строки `standalone` - без
приёмника, `hid-only` - из таблиц вендора).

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

Инспекция и управление приёмниками: живой паринг и отладочные превью.

```bat
gearport receiver slots [--json]
gearport receiver pair   <bolt|unifying> [--dry-run | --confirm] [--address AA:BB:CC:DD:EE:FF] [--json]
gearport receiver unpair <bolt|unifying> --slot N [--dry-run | --confirm] [--json]
```

- `slots` - слоты паринга приёмника; не пишет в устройство, но открывает приёмник
  для чтения регистров (на macOS требует Input Monitoring). Живой 0xB5-прогон
  на этом хосте блокируется `lghub_agent` (известный конфликт,
  `docs/reports/hw-matrix-status.md` §4).
- `pair` / `unpair` (0.2): `--dry-run` печатает байты, которые живой поток
  паринга записал бы в приёмник, ничего не трогая; `--confirm` ведёт живую
  сессию через `openlogi-device::pairing` (регистры приёмника пишутся,
  состояние приёмника меняется). Флаги `--dry-run` и `--confirm`
  взаимоисключающие; без одного из двух команда отказывает с ненулевым кодом.
  Для `bolt` адрес устройства (`--address`) обязателен. Занятый или
  заблокированный ресивер (например, `lghub_agent`) даёт понятную ошибку
  и `ExitCode::FAILURE`. `--json`: `{action, paired, slot, error}`.
  Спеки: `docs/specs/receiver-slots.md`, `docs/specs/receiver-pairing-protocol.md`;
  отчёт - `docs/reports/0.2-receiver-pair.md`.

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
Gearport. Песочничный `apply` в настоящие конфиг-каталоги не пишет;
живой путь `live` (0.2) пишет в рабочий каталог оператора `--dir`
(бэкапом и атомарно), пересечение с реальными конфиг-каталогами
(G HUB/LGS, `.config/gearport`) отклоняется до записи.

```bat
gearport migrate detect [--source ghub|lgs|both] [--json]
gearport migrate plan   [--source ghub|lgs] [--db ПУТЬ] [--json]
gearport migrate apply  --plan ПЛАН.json --sandbox КАТАЛОГ [--max-age Ч] [--force] [--json]
gearport migrate live   --plan ПЛАН.json --dir КАТАЛОГ --confirm [--force] [--max-age Ч] [--json]
gearport migrate verify --sandbox КАТАЛОГ [--json]
gearport migrate rollback --sandbox КАТАЛОГ [--json]
gearport migrate convert [--db ПУТЬ] --out ДРАФТ.toml [--force] [--json]
```

- `detect` - только чтение: какие источники G HUB / LGS установлены; код 2,
  если нет ни одного источника. Logi Options+ - отдельный адаптер
  `gearport-migrate options-plus detect [--json]` / `plan [--dir P] [--json]`
  (read-only, `docs/reports/0.2-optionsplus.md`).
- `plan` - read-only план миграции (JSON, контракт §3); `--source` - один
  источник на план (`ghub` по умолчанию, `lgs`).
- `apply` - применяет план в песочницу (никогда в настоящие конфиги); коды
  0/2/4/5/6 по `docs/specs/migrate-contract.md` §7; `--json` печатает
  `ApplyReport` c внутренним `verify`.
- `live` (0.2) - живой путь в рабочий каталог `--dir`: без `--confirm`
  отказ (код 2), ничего не пишется; с `--confirm` - бэкап каждого уже
  существующего целевого файла (`.gearport/backups/<plan_sha>/<n>-<файл>.<метка>.bak`),
  атомарная запись (`.tmp` + `rename`), sha256-верификация после записи,
  журнал `.gearport/manifest.json`. Повторный `live` с тем же планом
  идемпотентен; откат - штатный `rollback --sandbox КАТАЛОГ` (тот же
  `.gearport/`). Коды: 0, 2 (отказ/пересечение), 4 (план истёк),
  5 (частичная запись), 6 (расхождение верификации).
- `verify` / `rollback` - проверка песочницы (и живой каталог - тот же
  `.gearport/`) по хэшам (§1.4) и откат по журналу (§1.5); код 6 -
  ошибка `verify`/`rollback`.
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

### `gearport light` (0.3)

Standalone-свет (Litra) и обнаружение Keypad: тот же драйвер, что у
агента (HID++ `0x1990` + raw-фолбэк), но без агента - CLI открывает
устройство сам.

```bat
gearport light list
gearport light detect --vid <VID> --pid <PID>
gearport light status [--device ИМЯ]
gearport light on|off [--device ИМЯ]
gearport light brightness --percent 0..100 | --lumens N [--device ИМЯ]
gearport light temperature --kelvin N [--device ИМЯ]
```

- `list` - опознанные standalone-светы и их заявленные контроли
  (яркость, температура, питание).
- `detect` - лёгкий детект, только чтение и без открытия устройства:
  с `--vid`/`--pid` (взаимно обязательны) - lookup в таблицах
  `openlogi-device-registry`, строка вида `046d:c900 - Litra Glow
  (light) [illumination]`; без аргументов - обход standalone-инвентаря.
  Вердикт единый и из одного владельца (`category::detect`):
  `illumination` для Litra, `dry-run` - для MX Creative Keypad
  (`046d:c354`: идентичность подтверждена, ни чтения, ни записи по
  HID++ - только план). Неизвестная пара - строка «вердикта нет»,
  без угадывания.
- `status|on|off|brightness|temperature` - чтение и запись света;
  `--device ИМЯ` - подстрока имени или идентичности (при нескольких
  светах угадывание невозможно: ошибка до записи).
- **Ограничение записи:** путь записи реализован (драйвер `0x1990` +
  raw-фолбэк), но на живом железе не подтверждён: в репозитории нет
  USB-захвата Litra, поведение проверено только на скриптованных
  фонарях (`docs/DECISIONS.md`, 2026-10). Выход `--lumens` за
  диапазон, который свет заявил, или заявленный моделью, - ошибка
  драйвера.

Подробности: `docs/specs/litra-keypad-0.3.md` (§6, вердикт `Control`),
отчёты `docs/reports/0.3-litra-control.md`,
`0.3-litra-keypad-2.md`, `0.3-litra-keypad-3.md`.

### Legacy-устройства (0.3, каркас)

G110/G500/G600/G602/G700 - каркас `gearport-legacy` (`detect`/`parse`),
заведён в `docs/specs/legacy-0.3.md`. Честный статус: подтверждена
**только** G600 (`046d:c24a`, usage `0xff80:0x0080`, длина профилей
154 байта); содержимое байтов не записано. G602 существует только
через ресивер `046d:c537`; у G110/G500 нет ни одной подтверждённой
сущности, G700 - `[hypothesis]`. CLI-поверхности для них пока нет -
это следующий шаг, не документация этой волны.

Подробности: `docs/specs/legacy-0.3.md`,
`docs/reports/0.3-legacy-start.md`, `0.3-legacy-more.md`,
`0.3-legacy-more-2.md`, `0.3-legacy-parsers.md`,
`0.3-legacy-spec-advance.md`.

### `gearport guard` (0.2)

Блокировка автоустановки софта производителя (Logitech G HUB, LGS,
Logi Options+) по контракту `docs/specs/vendor-autoinstall-block.md`
(§3-§5, §9): политика - три канала реестра плюс `DenyDeviceIDs`.
`status` - только чтение, без записи; у него нет `--dry-run`.
`apply` и `rollback` по умолчанию работают как dry-run: политика и
текущие значения показаны, запись в реестр - только с `--confirm`.

```bat
gearport guard status   [--deny HWID]... [--json]
gearport guard apply    [--deny HWID]... [--json] [--confirm]
gearport guard rollback [--journal ПУТЬ] [--json] [--confirm]
```

- `status` - политика и текущие значения (чтение, без записи).
  `--deny` - HWID для `DenyDeviceIDs`; HWID `0x046d` (само Logitech)
  отклоняется.
- `apply` - без `--confirm` только план (ничего не меняется); с
  `--confirm` запись в `HKLM\...` (`KEY_WRITE | KEY_WOW64_64KEY`) и
  журнал. Журнал по умолчанию
  `%PROGRAMDATA%\Gearport\guard-journal.json` (или `%LOCALAPPDATA%`,
  если `PROGRAMDATA` недоступна).
- `rollback` - откат по журналу (отсутствующее значение = успех,
  идемпотентно); без `--confirm` - только показ журнала.

Отчёты: `docs/reports/0.2-guard-registry.md`, `docs/reports/0.2-guard-cli.md`.

### `gearport battery` (0.2)

Health-чтение батареи устройства из инвентаря: приоритет - снапшот
запущенного агента, иначе собственная энумерация процесса (тот же
источник, что и `list`).

```bat
gearport battery health [--json] [--device ИМЯ]
```

- `health` - вердикт по модели `openlogi-core::battery_health`
  (`Good` / `Fair` / `Degraded` / `Unknown`): `level_pct`,
  `voltage_mv`, `est_capacity_pct`, `est_cycles`, `source`.
  `--device` - устройство по подстроке имени (по умолчанию - первое
  с показанием батареи). `--json` - один JSON-документ.

Отчёт: `docs/reports/0.2-battery-health.md`, `docs/reports/0.2-battery-cli.md`.

### `gearport mic` (0.2)

Эндпоинты захвата (Core Audio, Windows): список и запись громкости /
мьюта. Запись идёт через `IAudioEndpointVolume` и видна всем
приложениям системы.

```bat
gearport mic list [--include-private | --redact-serial] [--json]
gearport mic volume N --confirm [--uid ПОДСТРОКА]
gearport mic mute on|off --confirm [--uid ПОДСТРОКА]
```

- `list` - эндпоинты с громкостью, мьютом и id; имена и id могут
  содержать имя человека, поэтому маскируются по `SerialPolicy`
  (по умолчанию скрыты; `--include-private` / `--redact-serial` -
  явный выбор, как у `devices`). `--json` - тот же список
  стабильной схемой (`schema_version`, `count`, `private_suppressed`,
  `endpoints[]` с `name`, `id`, `default`, `volume_pct`, `muted`,
  `state`), маскировка та же.
- `volume N` - громкость в процентах (0..=100); `mute on|off` - мьют.
  Только с `--confirm`: без него запись отказывает (меняется
  состояние звука машины, а не регистры устройства).
- `--uid` - точный id, либо подстрока id или USB-пути; по умолчанию
  первый эндпоинт.

Отчёт: `docs/reports/0.2-mic-set.md`.

### `gearport advice` / `gearport help` (0.2, в 0.3 - справочник 20+)

Справочник по устройствам из вкомпилированной базы `gearport-advice`
(данные в репозитории, валидация на каждый ответ, без сети). Каноническое
имя команды в 0.3 - `advice`, `help` - видимый алиас (`cmd.rs`,
`#[command(visible_alias = "help")]`). В 0.3-alpha все шесть файлов
`crates/gearport-advice/data/*.json` расширены до 20+ ответов;
схема AC3 не менялась. Текущие счётчики (волна 43, `ec750920`,
матрица покрытия `0.3-advice-matrix.md`): common 20, g502x 21, g710 20,
c547 20, c310 20 (после матрицы 21 - 20), mic-c310 20; гейт
`content_coverage_gate` - минимум 20 ответов на устройство.

```bat
gearport advice ЗАПРОС [--json] [--include-private | --redact-serial]
gearport help ЗАПРОС [--json]   :: тот же алиас
```

ЗАПРОС - имя устройства (`g502x`, `g710`, `c547`, `c310`, `mic-c310`,
`common`), USB-пара `vid:pid` (например, `046d:c547`) или подстрока
вопроса / ответа. `--json` печатает стабильный документ (`schema_version`,
`count`, `private_suppressed`, `items[]` с `device`, `matches`, `topic`,
`q`, `a`, `steps`, `source`, `updated`, `hits`). `--include-private` /
`--redact-serial` - маскировка приватных полей, как у `devices`/`mic`.
Ответов нет - ошибка и ненулевой код.

Отчёты: `docs/reports/0.2-advice-base.md`, `docs/reports/0.2-advice-content.md`,
`docs/reports/0.3-advice-20.md`, `docs/reports/0.3-advice-cli.md`.

## Импорт (0.1, живой путь 0.2)

Два пути, одна библиотека `gearport-migrate`:

- **CLI** (`gearport migrate`, см. выше): `detect` -> `plan` ->
  `apply --sandbox КАТАЛОГ` -> `verify` -> `rollback`. Запись только в
  песочницу; `.gearport/manifest.json` - журнал отката с хэшами.
  0.2: `migrate live --plan ПЛАН.json --dir КАТАЛОГ --confirm` - живой
  путь в рабочий каталог (бэкап, атомарная запись, sha256-верификация);
  без `--confirm` отказ, код 2.
- **GUI** (`dist\openlogi-desktop.exe`, кнопка `Import` в шапке Home):
  мастер импорта (`windows/import_wizard.rs`) - выбор источника (G HUB /
  LGS), предпросмотр плана, папка песочницы (по умолчанию
  `%TEMP%\gearport-migrate-<pid>`), кнопки `Apply` / `Verify` / `Rollback`
  со строкой статуса и кодами 0/2/4/5/6. В 0.2 мастер правит план перед
  `apply` (`Exclude`/`Restore`, `Change target`, `Reset plan`; правки
  живут в UI-модели, в IPC-контракт пока не уходят). Все операции идут
  через IPC (`Agent::run_migrate`, ПРОТОКОЛ 49), рендер не трогает ни
  shell, ни HID. Подробности - `docs/reports/0.1-ui-import.md`,
  `docs/reports/0.2-import-edit.md`.

## UI

Экраны 0.1 (план §9) и их статус (сводка в `docs/reports/0.1-release.md` §5):

| Экран | Статус |
|---|---|
| Единый сгруппированный список устройств (`app/home/unified.rs`) | готов (0.3: собственные секции «Light» и «Keypad» вместо фолбэков) |
| Read-only инспектор (`features/inspector.rs`) | готов (0.2: вкладка «Советы», здоровье батареи; 0.3: тесты для Litra и MX Creative Keypad) |
| Мастер импорта (`windows/import_wizard.rs`) | готов (0.2: правка плана до `apply`) |
| Настройки G502 X Lightspeed (0.2) | готов (`0.2-g502-ui.md`) |
| Панель G710+ (LED/игровой режим) | нет (0.2: только модели и IPC) |
| Экраны макросов и пер-приложенческих профилей | нет (0.2: только модели `openlogi-core`) |

Скриншоты: [`docs/reports/ui-0.1-main.png`](docs/reports/ui-0.1-main.png) -
главное окно, снято `scripts/capture-ui.ps1` (отчёт
[`docs/reports/ui-screenshot.md`](docs/reports/ui-screenshot.md)). Полный
чек-лист съёмки (`ui-0.1-*.png`) - [`docs/reports/ui-acceptance-checklist.md`](docs/reports/ui-acceptance-checklist.md).

## Ограничения (актуально на 0.3-alpha, 29.12.2026)

По [`0.3-release.md`](docs/reports/0.3-release.md) (и наследуя
[`0.2-release.md`](docs/reports/0.2-release.md),
[`acceptance-0.2.md`](docs/reports/acceptance-0.2.md)):

- MSI не собран: WiX/candle/light на этом ПК отсутствуют;
  `OpenLogi.wxs` проверен статически; альтернатива -
  `dist\gearport-0.2.0.zip` (с сайдкаром `.sha256`).
- Winget-манифест (`packaging\winget\`) содержит плейсхолдеры
  `InstallerSha256`/`InstallerUrl` - заменить при первой публичной
  выкладке; сабмит в `microsoft/winget-pkgs` - ручной шаг.
- Живые прогоны 0.2 (G710+ запись, C547 `pair`/`unpair`, C310/mic set,
  `guard apply --confirm`, чистая VM) не выполнялись - требуют
  подтверждения владельца и железа.
- G502 X LS в спячке: `battery`/`firmware` = `null`; слот 1
  `online: false`.
- G710+: запись фичи 9 (remap) не верифицируема по read-back -
  USBPcap-эталон обязателен до продакшна; панель G710+ в GUI не
  реализована (есть только модели и IPC).
- Макросы и именованные профили - только модели `openlogi-core`
  (`macros-core`, `NamedProfile`); UI-экранов нет.
- Миграция: `apply` - только песочница; `live` - рабочий каталог с
  `--confirm`, бэкапом и верификацией; `convert` даёт черновик конфига,
  не готовый профиль; адаптер Logi Options+ - read-only, эталонного
  дампа реального Options+ нет.
- Гарнитуры/микрофоны (`camera_audio`, `mic`) - только Windows.
- Приватность (по `0.1-security-status.md`): пункты F8 (`redact_home`),
  F9 (ключи `config.toml` с серийником), F15 (серийник приёмника в
  `list`) в 0.2 не закрывались.
- Гейты на приёмочном HEAD 0.2 (`de3e5218`): `fmt --all -- --check`
  красный (регрессия мержа, 14 блоков), `clippy --workspace --all-targets`
  - 0; 2 таргета тестов с падениями вне кода 0.2 (детали -
  `acceptance-0.2.md` §6).
- Второй вендор (`gearport-vendor-*`) не реализован, спека есть
  (`docs/specs/vendor-modularity.md`).
- Litra (0.3): путь записи в драйвере реализован, но на живом железе
  не подтверждён - в репозитории нет USB-захвата Litra, поведение
  проверено только на скриптованных фонарях (`DECISIONS.md` 2026-10);
  живой прогон - следующий шаг. Гейт `--confirm` и `light plan`/
  `describe` есть в дереве тега `0.3-alpha` (`2e521ac5`), но не в
  выпущенном зипе (сборка `14b500ac`): в зипе запись света идёт
  без гейта - для записи нужна сборка из хеда тега.
- MX Creative Keypad (0.3): `dry-run` - идентичность подтверждена, но
  ни чтения, ни записи по HID++ (грид и LCD - vendor-канал `0x13`/`0x14`,
  не фича); панели управления в GUI нет.
- Legacy-устройства (0.3): каркас `gearport-legacy` подтверждает
  только G600 (id и длина профилей, содержимое не записано);
  G110/G500 не подтверждены, G602 - только ресивер, G700 -
  `[hypothesis]`; CLI-поверхности нет (`docs/specs/legacy-0.3.md`).

## Ссылки

- [`docs/reports/0.3-release.md`](docs/reports/0.3-release.md) - отчёт
  0.3-alpha: артефакты, проверки, честные границы;
  [`docs/reports/acceptance-0.3.md`](docs/reports/acceptance-0.3.md) -
  критерии готовности против факта.
- [`docs/reports/0.2-release.md`](docs/reports/0.2-release.md) - отчёт
  0.2: артефакты, тесты, гейты, открытые пункты;
  [`docs/reports/acceptance-0.2.md`](docs/reports/acceptance-0.2.md) -
  критерии готовности против факта.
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
- `litra-keypad-0.3.md` - каркас Litra/Keypad и вердикт `Control`
  (`illumination`/`dry-run`)
- `ui-inspector-plan.md` - план UI-инспектора

Отчёты и логи (`docs/reports/`):

- `0.1-release.md` - отчёт 0.1; `acceptance.md` - критерии готовности
- `0.2-release.md`, `acceptance-0.2.md` - отчёт 0.2 и критерии готовности
  против факта; `0.2-notes.md` - краткая документационная заметка 0.2
- `0.2-guard-*.md`, `0.2-battery-*.md`, `0.2-mic-set.md`,
  `0.2-advice-*.md`, `0.2-macros.md`, `0.2-profiles.md` - отчёты
  волн 30-35 (guard, батарея, микрофон, советы, макросы, профили)
- `0.2-g710-*.md`, `0.2-receiver-pair.md`, `0.2-migrate-live.md`,
  `0.2-optionsplus.md` - G710+, паринг, живой путь миграции,
  Logi Options+
- `0.3-litra-control.md`, `0.3-litra-keypad-2.md`, `0.3-litra-keypad-3.md`,
  `0.3-ui-light-keypad.md`, `0.3-docs-light-legacy.md` - Litra,
  Keypad и этот документационный отчёт 0.3
- `0.3-legacy-*.md` - каркас G110/G500/G600/G602/G700 (волны 36-40)
- `0.3-advice-20.md`, `0.3-advice-cli.md` - советы 20+ и `advice` CLI
- `0.3-arm64-ci.md`, `0.3-unix-audit.md`, `0.3-upstream-prep.md`,
  `0.3-demo.md`, `0.3-optionsplus-live.md` - инфраструктурные отчёты
- `0.3-guard-vm-scenario.md`, `0.3-wp9-remain.md` - сценарий guard на ВМ
  и остаток WP9
- `0.3-gates.md`, `0.3-gates-final.md`, `0.3-workspace-tests.md`,
  `0.3-verification.md`, `0.3-release-verify.md`, `0.3-pr-draft.md`,
  `acceptance-0.3.md` - гейты, верификация сборки и приёмка 0.3-alpha
- [`0.4-progress.md`](docs/reports/0.4-progress.md) - волна 0.4:
  состояние команд `advice`/`light`/`legacy`/`guard`, исправление
  тегов и хеши (wave42 review M-1/M-2), итог волны 44 (0.4-alpha):
  `0.4-advice-cli.md`, `0.4-optionsplus-synthetic.md`,
  `0.4-ui-light-keypad.md`, `0.4-linux-build.md`,
  `0.4-arm64-check.md`, `0.4-gates.md`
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