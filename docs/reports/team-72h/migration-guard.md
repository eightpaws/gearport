# 72h: живой импорт и вендор-гвард - матрица готовности (блок C/D)

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w4`, ветка `wave53/w4`.
Роль обзора: инженер миграции и защиты (G HUB/LGS, guard).
Код не менялся, сборка не запускалась; отчёт только.
Основа: `docs/specs/migrate-contract.md`, `docs/specs/vendor-autoinstall-block.md`,
`docs/reports/bugs-summary.md`, `docs/reports/72h-C-w2e.md`, `docs/reports/72h-C-w9c.md`,
код: `crates/gearport-migrate/src/*`, `crates/gearport-guard/src/*`,
`crates/openlogi-cli/src/cmd/{migrate,guard}.rs`, `crates/openlogi-ipc/src/ipc.rs`,
`crates/openlogi-agent-core/src/migrate.rs`, `crates/openlogi-desktop/src/windows/import_wizard.rs`,
`crates/openlogi-agent/src/autostart/*`.

## 1. Готовность живого импорта G HUB/LGS

### 1.1 Что уже есть (проверено по дереву)

| Слой | Что есть | Файлы |
|---|---|---|
| Библиотека | `detect` (G HUB `settings.db` + `-wal`, LGS-каталог, `HKCU`-маркеры), `plan` (G HUB) и `lgs_plan` (LGS), `apply_sandbox`, `verify_sandbox`, `rollback_manifest`, `convert`, `apply_live` | `crates/gearport-migrate/src/{detect,plan,lgs_plan,sandbox,live,rollback_manifest,convert}.rs` |
| CLI | `openlogi migrate detect/plan/apply/live/convert/verify/rollback`; коды 0/2/4/5/6 по контракту, `contract_exit_code` пробрасывает коды `SandboxError`/`LiveError` (находка INFO-9 закрыта) | `crates/openlogi-cli/src/cmd/migrate.rs` |
| Агент (IPC) | `run_migrate`: `Detect`, `DetectBoth`, `Plan`, `Apply{sandbox}`, `Verify`, `Rollback`, `Status`; ФС-работа на `spawn_blocking` | `crates/openlogi-agent-core/src/migrate.rs`, `crates/openlogi-ipc/src/ipc.rs:1298-1363` |
| GUI | Мастер импорта: `DetectBoth` при открытии, план с ретаргетом и включением/исключением строк, `apply` в песочницу, `verify`, `rollback`, статус журнала | `crates/openlogi-desktop/src/windows/import_wizard.rs` |

Ключевые свойства живого пути, подтверждённые тестами:

- `--confirm` обязателен: без него `LiveError::Refused` (код 2), запись не начинается (`live.rs:143-145`).
- Идемпотентность: повторный `apply_live` с тем же `plan_sha256` и `status == "applied"` не трогает файлы и возвращает `skipped` без записи (`live.rs:174-200`).
- Бэкап существующих целей с меткой времени (`backup_stamp`, `live.rs:52-54`), коллизии имён получают счётчик (`live_backup_name_collisions_get_counter_suffix`).
- Откат: `rollback_live` по `.gearport/manifest.json`, байт-в-байт, с проверкой `sha256`; частично несовпавший откат не переводит журнал в `rolled_back` (`cmd/migrate.rs:452-487`).
- Реальные конфиг-каталоги (`LGHUB`, `Logitech`, `~/.config/gearport`, `~/.config/openlogi`, `.logitechGamingSoftware`, `.logitechgame`) отклоняются до записи, канонические пути, регистр, `..` и симлинк-ходы не обходят проверку (`sandbox.rs:602-673`).
- Проверка `item.id` до создания каталога (закрытие `migrate-HIGH-1`, `live.rs:157-159`).
- Тестов: 8 в `live.rs`, более 40 в `cmd/migrate.rs` (включая `apply_run_writes_targets_verifies_and_is_idempotent`, `live_rejects_real_config_dir_before_writes`, `live_rejects_unsafe_item_ids`).

### 1.2 Чего не хватает для живого сценария и GUI

| # | Пробел | Доказательство | Влияние |
|---|---|---|---|
| 1 | В IPC нет варианта `Live`: `MigrateRequest` содержит только `Apply{sandbox}`; `live` достижим лишь из CLI | `ipc.rs:1325-1363` (перечень вариантов), `import_wizard.rs:416-431` (только `MigrateRequest::Apply`) | GUI-сценарий «живой импорт» невозможен: мастер умеет только песочницу. Нужен новый `MigrateRequest::Live{dir, confirm, force}` (append-only), `PROTOCOL_VERSION` +, регенерация `wire_format`-гейтов |
| 2 | `apply_live` не может писать в рабочий конфиг: `real_config_dirs()` запрещает `~/.config/gearport` и `~/.config/openlogi`; целевой каталог «рабочей» конфига не согласован ни в контракте, ни в коде | `sandbox.rs:602-625` | Главный блок живого импорта. Нужно решить, куда пишет `live` (рабочий каталог вне запретов) и убрать `.config/*` из запрета только для `live --dir`, сохранив запрет для `convert`/`apply`/`sandbox` |
| 3 | Нет промежуточного прогресса: `run_migrate` даёт один ответ по завершении, мастер держит `busy`-маркер | `import_wizard.rs:320-341` | На длинном плане пользователь видит «зависание». Минимум: фазовый статус (`detect -> plan -> apply -> verify`), максимум: события |
| 4 | `convert` строит TOML только из G HUB-плана; LGS-план в `convert` не поддержан | `cmd/migrate.rs:494-501` (`convert_cmd` жёстко `plan::plan(&db)`) | Для LGS-источника нужен отдельный конвертер или решение отказаться от LGS-TOML в 0.1.x |
| 5 | `plan --source lgs` не сообщает о конфликте G HUB/LGS; конфликт живёт только в `detect` | `cmd/migrate.rs:885-892` (печать `CONFLICT`), `lgs_plan` без кросс-проверки | Владелец может построить LGS-план, не зная, что G HUB активен. Нужна проверка в `plan_lgs_cmd` |
| 6 | Нет покрытия «прерванного» живого отката: состояние `partial` в `live` не покрыто тестом (в `guard` такой тест есть) | `live.rs` (тесты 8 шт., `partial` не среди них) | Отказ между записью `manifest` и `rollback` обязан оставаться видимым |

### 1.3 Итог по готовности

Ядро импорта (детект, план, песочница, живой путь, бэкап, откат, коды контракта)
готово и покрыто тестами. Для полупроизводного сценария не хватает трёх вещей:
`Live`-вариант в IPC с подтверждением; согласованный целевой каталог рабочего
конфига (пробел 2); фазовый статус в мастере. Это задачи 1/2/3 из раздела 4.

## 2. Отключение/возврат G HUB/LGS

### 2.1 Что есть в `gearport-guard`

- Политека из трёх каналов в машинном контексте: `ExcludeWUDriversInQualityUpdate` (WindowsUpdate), `PreventDeviceMetadataFromNetwork` (Device Metadata), `DenyDeviceIDs`/`DenyDeviceIDsRetroactive` (DeviceInstall) - `policy.rs:38-84`.
- Жёсткий гейт: HWID `046d` (и `VID_046D`/`VEN_046D` в любом регистре) отклоняется, пустые HWID отклоняются (`policy.rs:97-113`) - железо не ломается.
- `WindowsRegistryBackend`: только `HKLM\`, только `REG_DWORD`, только пары из `default_policy` (allowlist), отказ до первого системного вызова; `NotFound` != ошибка доступа; `KEY_WOW64_64KEY` (`windows.rs`).
- Журнал: JSON, атомарная запись (temp + rename), запись журнала до реестра, ротация прежнего снимка, выбор самого свежего журнала по `created_unix`, откат EXACT-значений (`cmd/guard.rs:152-227`, спецификация §9).
- `apply`/`rollback` по умолчанию dry-run, запись только с `--confirm`; на хосте без Windows реестр отказывается читать/писать (`cmd/guard.rs:379-400`).
- Тесты: 19 в `gearport-guard`, 26 тест-функций в `cmd/guard.rs`; `open` в `bugs-summary.md`: `guard-LOW-1..6` (в том числе `DenyDeviceIDs` формы значения - требует ВМ).

### 2.2 Чего нет (по `vendor-autoinstall-block.md` и задаче «отключить/вернуть»)

| # | пробел | Доказательство |
|---|---|---|
| 1 | `SearchOrderConfig` не включена в `default_policy` - спека §3 требует второе значение в `DriverSearching`; значение фиксируется только чистой ВМ | `policy.rs:44-57`; спека §3 |
| 2 | Службы не трогаются: `LGHUBUpdaterService`, `LogiRegistryService`, `OptionsPlusUpdaterService` (`Start=4`) | `git grep` по этим именам и `Start=4` в `crates/`: 0 совпадений; спека §7 |
| 3 | Процессы не останавливаются: `lghub.exe`, `lghub_agent.exe`, `lghub_updater.exe`, `LCore.exe`, `logioptions*` | `git grep` по `taskkill`/kill: 0 в `crates/`; `openlogi-hook/src/lib.rs:405-406` содержит эти имена только для «известных конфликтных входов», не для остановки |
| 4 | `HKCU`-автозапуск (`...\Run`, `StartupApproved`) не чистится; в репозитории есть только собственный автозапуск агента (`openlogi-agent/src/autostart/windows.rs`, HKCU Run) - это не функция отключения | `git grep`: пусто |
| 5 | PnP-наблюдение против «гонки установщика» (спека §6) не реализовано | спека §6; в коде нет |

### 2.3 Права, безопасность, откат

- Запись в `HKLM` требует админ-учётки (MSI-контекст); `WindowsPortable` - тот же журнал в `LOCALAPPDATA`. Явной проверки «HKLM открыт на запись» до первой записи нет; на практике первая запись падает с `PermissionDenied` - не «молча», но и не «до начала».
- Машинные политики влияют на все устройства на машине (спека §11 п.1): митигация - информационный текст и откат.
- `DenyDeviceIDs` с HWID `046d` ломает железо и отклоняется на входе (спека §5 п.1; `policy.rs`).
- ГПО домена может переопределить `/Policies` (спека §11 п.3).
- Откат: EXACT по журналу; `rollback` выбирает самый свежий журнал, ротация не затирает прежние снимки.
- Риск для системы: остановка вендорских процессов и снятие `HKCU Run` без бэкапа значений `Run` гремит чужим настройкам - поэтому компонент обязан ведать журнал `Run`-значений и возвращать EXACT.

### 2.4 Оформление в отдельный компонент

Предложение: `gearport-vendor-reattach` (или `gearport-guard::sc`), расширяющий существующий контракт:

- Источник истины - `policy`-модуль `guard`: список служб и `Run`-параметров живёт рядом с уже существующим `default_policy`, а не в новых файлах.
- SC-операции: `sc query <имя>`, `sc stop`, `sc config <имя> start= disabled` (= `Start=4`), снятие `HKCU...\Run` и `StartupApproved`, `taskkill /F` только по списку вендорских бинарников.
- Журнал: тот же `Journal`-формат (`journal.rs`), атомарность и EXACT-откат переиспользуются; `Run`-значения пишутся в журнал с `previous`/отсутствием.
- `--confirm` и dry-run по умолчанию - как у `guard`.
- Тесты: `MemoryBackend`/мок `sc` для юнит-тестов; живые проверки - только на ВМ/ПК владельца (сквозной доступ к службам).

## 3. Что закрывается юнит/CLI-тестами, что требует ВМ/прав

| Действие | Метод |
|---|---|
| Идемпотентность, бэкап, откат, `Denied`-пути (`live`/`sandbox`) | юнит (`live.rs`, `sandbox.rs`, `cmd/migrate.rs`) |
| `convert` G HUB -> TOML, обратная десериализация (`convert_roundtrips_devices`) | юнит |
| `path_escapes_real_config_dirs` (регистр, `..`, симлинк) | юнит |
| `validate_plan`, коды контракта §7 | юнит |
| `guard`: `blocked_ids`, `newest_journal`, атомарный `save`, `--dry-run` | юнит |
| `SearchOrderConfig` + `DenyDeviceIDs` (факт влияния) | ВМ + права, спека §10 |
| `Start=4`, `taskkill`, снятие `Run`-значений | ВМ + права администратора |
| Живой `apply` в рабочий каталог | ПК владельца (после задач 1/2) |
| Чистая ВМ (§10): `pnputil`, `Get-Service LGHUB*`, перезагрузка | ПК владельца/ВМ, до релиза 0.1.x |

План проверки на ПК владельца (в рамках блока C):

1. `openlogi devices` - зафиксировать список (`046d:c24d`, мышь, ресивер).
2. `openlogi migrate detect` - при `CONFLICT` выбрать `--source`.
3. `openlogi migrate plan --source <...>` - план печатается в stdout, ничего не пишется.
4. `openlogi migrate apply --sandbox <dir>` + `verify` (сначала всегда песочница).
5. `openlogi migrate live --dir <рабочий-каталог> --confirm` (после задач 1/2).
6. Перезагрузка, повторный `live` (идемпотентность), проверка «устройства живы».
7. `openlogi guard status`; `guard apply --deny ... --confirm`; проверка служб (`sc query`, `Get-Service LGHUB*`); `guard rollback`.
8. `rollback` после `live`: `verify` (код 6 при `ok=false`).
9. Лог ошибок: `--json`-режим (`MigrateResponse.error`).

## 4. Задачи, файлы, часы, порядок

| # | Задача | Файлы | Часы |
|---|---|---|---|
| 1 | `MigrateRequest::Live{dir, confirm, force}` в IPC + обработчик в `agent-core` + `wire_format`-гейт, `PROTOCOL_VERSION` + | `openlogi-ipc/src/ipc.rs`, `openlogi-agent-core/src/migrate.rs`, `openlogi-ipc/tests/wire_format.rs` | 3 |
| 2 | Согласовать целевой каталог `live --dir`: рабочий конфиг вне `real_config_dirs`; запрет `.config/*` - только для `convert`/`apply`/`sandbox` | `gearport-migrate/src/sandbox.rs:602-625`, `live.rs`, тесты | 2 |
| 3 | Фазовый статус в `import_wizard` (detect -> plan -> apply -> verify) + диалог подтверждения живого применения | `openlogi-desktop/src/windows/import_wizard.rs` | 3 |
| 4 | `convert`: LGS-план -> TOML (или явное «не поддерживается») | `openlogi-cli/src/cmd/migrate.rs:494-501`, `convert.rs` | 2 |
| 5 | `guard`: `SearchOrderConfig` в `default_policy` + тест значения (ВМ-фиксация) | `gearport-guard/src/policy.rs` | 2 |
| 6 | `sc`-модуль: `Start=4` служб, `taskkill` по списку, `Run`/`StartupApproved` с журналом (2.4) | `gearport-guard/src/sc.rs` (новый) или `gearport-vendor-reattach` | 4 код + 3 ВМ |
| 7 | ВМ-тест §10: `046d`-гейт, `Start=4`, `rollback`, перезагрузка | чистая ВМ ( Windows 10 21H2/11) | 3 |
| 8 | Покрытие «прерванного `live`-отката» тестом + `partial`-состояние | `live.rs`, `cmd/migrate.rs` | 1 |
| 9 | `import_wizard`: проброс `MigrateResponse.error` в `last_error` (формат уже есть, проверить вывод) | `import_wizard.rs:335-341` | 1 |

Итого: ~11 ч кода + ~9 ч ВМ/права. Порядок внутри 72h (блоки C/D): 2 -> 1 -> 5 (параллельно) ->
7 (ВМ) -> 3 -> 4 -> 8 -> 9. Задача 2 - первый шаг: без неё `live` не принимает рабочий каталог
и весь живой сценарий стоит.

## 5. Риски

1. `live --dir` и рабочий каталог (задача 2) - главный блокер живого импорта; риск: коллизия «нельзя писать в `.config/gearport`» против «нужно писать в рабочий конфиг». Решение: сузить запрет до `convert`/`apply`/`sandbox`, отдельный тест-профиль на `live`.
2. `sc`-модуль (задача 6): остановка чужих процессов - высокий риск для системы; митигация: только список из спеки §7, `--confirm`, журнал `Run`-значений, EXACT-откат; `taskkill` только по исполняемым именам, не по «всему, что похоже».
3. ВМ/права (задачи 5/6/7): без чистой ВМ и админ-контекста результаты не принимаются (спека §10); на доменной машине ГПО может переопределить политики.
4. Риск синхронизации: `ipc.rs` - конвейер `PROTOCOL_VERSION`; пропуск thẻ версии ломает `wire_format` (правило в `crates/openlogi-ipc/AGENTS.md`).

## 6. Выводы

1. Ядро живого импорта готово и хорошо покрыто тестами; для сценария «импорт из GUI в рабочий конфиг» не хватает `Live`-варианта в IPC и согласованного целевого каталога (задачи 1/2) - это первый шаг на ночном блоке.
2. `guard` закрывает только три реестровых канала автоустановки; отключение самого вендорского стека (`Start=4`, `taskkill`, `HKCU Run`) в репозитории не реализовано ни в каком виде (0 совпадений по `git grep`) - нужен отдельный `sc`-компонент (задача 6) с тем же журнальным контрактом.
3. ВМ и права - обязательная часть приёмки: эффект `DenyDeviceIDs`/`SearchOrderConfig`, `Start=4`, перезагрузка. Без них 0.1.x к релизу не допускать.
4. Порядок 72-часового прогона: 2 -> 1 -> 5 -> 7 -> 3 -> 4 -> 8 -> 9; задачи 2/1 делают живой импорт, 6/7 делают отключение вендора, остальные - полировка мастера.

## 7. Источники, прочитанные для этого отчёта

- `docs/specs/migrate-contract.md` (полностью)
- `docs/specs/vendor-autoinstall-block.md` (полностью)
- `docs/reports/bugs-summary.md` (полностью)
- `docs/specs/g710-write-plan.md`, `g710-usbpcap-plan.md` (обзорно)
- `crates/gearport-migrate/src/{live,sandbox,lgs_plan}.rs` (частично, ключевые инварианты)
- `crates/gearport-guard/src/{policy,lib,windows}.rs` (полностью)
- `crates/openlogi-cli/src/cmd/{migrate,guard}.rs` (почти полностью)
- `crates/openlogi-ipc/src/ipc.rs` (зона `MigrateRequest`/`G710Request`)
- `crates/openlogi-agent-core/src/migrate.rs` (полностью)
- `crates/openlogi-desktop/src/windows/import_wizard.rs` (ключевые фрагменты)
- `crates/openlogi-agent/src/autostart/*` (кратко)