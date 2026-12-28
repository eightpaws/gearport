# Security audit: gearport-migrate, gearport-legacy, openlogi-cli (migrate/devices)

Дата: 28.12.2026. Branch: `wave14/w7`. Код не менялся - только этот отчёт.

## Зона аудита

- `crates/gearport-migrate/src/` — `main.rs`, `detect.rs`, `ghub.rs`, `lgs.rs`,
  `lgs/windows.rs`, `plan.rs`, `sandbox.rs`, `backup.rs`, `files.rs`,
  `sqlite_ro.rs`, `sqlite_hdr.rs`, `wal.rs`, `secrets.rs`, `timestamp.rs`.
- `crates/gearport-legacy/src/` — `writer.rs` (SimulatedDevice/WritePlan),
  `session.rs`, `encode.rs`, `record.rs`, `led.rs`, `backlight.rs`,
  `mapping.rs`, `events.rs`, `game_mode.rs`.
- `crates/openlogi-cli/src/cmd/migrate.rs`, `crates/openlogi-cli/src/cmd/devices.rs`,
  `crates/openlogi-cli/src/agent.rs` (путь снапшота).

## Проверка

- Чтение исходников зон (полный обзор модулей).
- `cargo test -p gearport-migrate` — 80/80 OK (включая `resolve_rejects_*`,
  `ensure_sandbox_rejects_overlap_with_real_config`,
  `plan_json_never_leaks_secret_values`).
- `cargo test -p openlogi-cli` — 262/262 OK (CLI-поверхность `migrate`,
  политика серийников `devices`).
- `cargo test -p gearport-legacy` — OK.
- Прогон через `D:\work\gearport\cargo-msvc.cmd`.

## Итог

Критических утечек секретов и путей выхода песочницы из штатного сценария
не найдено. Маскирование секретов (`secrets::name_is_secret`: substring +
exact после нормализации), запись плана только внутрь песочницы, резервные
копии с SHA-256-верификацией, сухой рид-райв G710+ без доступа к HID -
всё на месте и покрыто тестами. Ниже - находки по убыванию значимости.

## Находки

### 1. MEDIUM - `ensure_sandbox`: однонаправленная и неканонизированная проверка пересечения

`crates/gearport-migrate/src/sandbox.rs:613-636`.

Проверка отклоняет только `dir == cfg` и `dir.starts_with(cfg)` - то есть
случай, когда песочница лежит внутри реального конфиг-каталога. Обратный
случай - песочница является родителем конфиг-каталога (например,
`--sandbox %USERPROFILE%\.config`) - не отклоняется: `dir.starts_with(cfg)`
для него ложно, а каталог `cfg` внутри песочницы. После этого цель плана
`gearport/config.toml` резолвится внутри песочницы и запись уходит в
реальный конфиг `%USERPROFILE%\.config\gearport`.

Дополнительно: `forbidden_dirs` канонизированы (`path.canonicalize()`), а
`dir` сравнивается как есть, строково. Альтернативные формы пути
(иной регистр, `..`-компоненты, джамкшены на Windows) обходят обе проверки,
хотя физически указывают на тот же каталог.

Практический риск ограничен: `--sandbox` - аргумент самого оператора, и
вредоносный план пишет детерминизированный JSON-конверт (`item_content`),
а не произвольные байты. Но документ-заявление "песочница не должна
пересекаться с реальными местами конфигов" (docstring `sandbox.rs:10-13`)
реализуется только в одну сторону.

Рекомендация: сравнивать канонизированный `dir` с канонизированными
`cfg` в обе стороны (`dir.starts_with(cfg) || cfg.starts_with(dir)`).

### 2. LOW - `resolve_target`: симлинки не резолвятся

`crates/gearport-migrate/src/sandbox.rs:641-667`.

Проверка идёт по компонентам без `canonicalize`, поэтому заранее
подложенный симлинк внутри песочницы уводит `fs::write` наружу. Требуется
атакующий с записью в каталог песочницы (что для изолированного
`%TEMP%`-каталога маловероятно); фиксируется как known limitation.

### 3. LOW - `sha256_prefix`: 48-битный отпечаток секрета в выходном JSON

`crates/gearport-migrate/src/plan.rs:271-284`.

`mask_value` кладёт в план первые 12 hex-символов SHA-256 секретного
значения. Для значений с высокой энтропией это безопасно, но для
угадываемых (короткие токены, дублирующиеся значения) отпечаток позволяет
офлайн проверить догадку. Хэш - только дедуп-маркер, как и заявлено;
риск - на стороне того, кто получает план outside.

### 4. LOW - `backup`: тихое перезаписывание существующих файлов в `--dest`

`crates/gearport-migrate/src/backup.rs:70-106`, `files.rs:34`.

`File::create` в `copy_verified` обрезает уже существующий файл в целевом
каталоге без проверки и подтверждения. `--dest` не ограничен; это
инструмент назначения, но повторный запуск с тем же `--dest` молча
перетирает прежнюю резервную копию.

### 5. INFO - LGS-проба эхоит имена не-секретных значений реестра

`crates/gearport-migrate/src/lgs/windows.rs:39-47, 101-112`.

`other_value_names` печатает имена значений HKCU-ключа, не попавшие ни в
whitelist, ни в blacklist. Значения не читаются, но имена могут нести
пользовательскую информацию. Для OT-диагностики приемлемо.

### 6. INFO - `devices --include-private` печатает серийники без подтверждения

`crates/openlogi-cli/src/cmd/devices.rs:37-41`.

Дефолт скрывает серийники (`SerialPolicy::Suppress`),
`--redact-serial` заменяет на `<redacted>`, `private_suppressed` помечен
в JSON - корректно по `devinfo-contract.md` §4. `--include-private`
(диагностический) выводит серийник как есть; флаг явно конфликтует с
`--redact-serial` - риск принят оператором.

### 7. INFO - Доверие переменным окружения

`ghub.rs:64`, `lgs/windows.rs:175,231`, `sandbox.rs:573-601`,
`cmd/migrate.rs:124-128`.

`LOCALAPPDATA`, `TEMP/TMP`, `USERPROFILE/HOME` - единственные источники
путей. Под подменённым окружением зонды и `default_sandbox_dir` уйдут в
другие каталоги; все операции там - либо чтение (`detect`, `plan`), либо
запись в явно заданный `--sandbox`. Влияние на безопасность низкое.

## Что проверено и не требует действий

- Секреты: `plan.rs` читает только whitelist-колонки и маскирует
  `signature`; `serialNumber` не читается вовсе; черная списочная
  нормализация покрывает `serial_number`, `hostId`, `AuthToken` и т.п.
  (тесты `secrets.rs`, `plan_json_never_leaks_secret_values`).
- Песочница `apply`: бэкап перед записью (байт-в-байт или `.absent`),
  состояние в `.gearport/apply-state.json`, идемпотентность по
  `plan_sha256`, `rollback_sandbox` не трогает источники, коды выхода §7
  (`sandbox.rs`).
- SQLite: только `File::open` (read), WAL реплейится в памяти, глубина
  b-tree и цепочки overflow ограничены (`sqlite_ro.rs`, `wal.rs`).
- `gearport-legacy`: `SimulatedDevice` не держит HID-хэндл, запись -
  только dry-run с round-trip-верификацией; реального канала нет
  (`writer.rs`, `session.rs`).
- `devices`: read-only, серийники скрыты по умолчанию, battery-гейт по
  `online`, `firmware` всегда `null` (`devices.rs`, `devinfo-contract.md`).

## Рекомендации (приоритет)

1. Закрыть находку 1: двусторонняя проверка пересечения + канонизация `dir`
   перед сравнением в `ensure_sandbox` (с ast-grep-гардом по желанию).
2. Для находки 4: отказ перезаписывать существующий `settings.db` в
   `--dest` без явного флага.
3. Симлинки (находка 2) - задокументировать как ограничение либо
   `canonicalize` целевой файл перед `fs::write`.

Отчёт подготовлен без изменения кода; все утверждения опираются на
прочитанные исходники и зелёный прогон тестов трёх крейтов.