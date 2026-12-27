# 72h-D-w2b: WP7 - plan() в крейте gearport-migrate (read-only G HUB settings.db)

Дата: 2026-12-28. Ветка: `wave6/w2`, worktree `D:\work\gearport-wt\w2`.

## Что сделано

1. `crates/gearport-migrate/src/sqlite_ro.rs` - минимальный read-only
   ридер SQLite без внешнего стека: заголовок, `sqlite_master`, обход
   table b-tree (leaf + interior), сборка payload через overflow-цепочки,
   декодирование record (serial types, varint, знаковые big-endian ints).
   Страницы сначала резолвятся из WAL (последний committed кадр), затем из
   основного файла; файл открывается только на чтение.
2. `crates/gearport-migrate/src/plan.rs` - `plan(db_path) -> MigrationPlan`
   (Rust-двойник `tools/migrate_plan.py`): белый список таблиц/колонок
   (`data`: `_id`, `_date_created`, `file`; `snapshots` только в отчёте),
   чтение `data.file` (`_id INTEGER PRIMARY KEY` = rowid, в записи NULL),
   разбор JSON, устройства по белым полям `modelId`/`baseModelId`/`type`/
   `signature`, маскирование секретных имён (`name_is_secret`) через
   `sha256`-префикс, профили и маппинг assignments (`g6..g9` verified,
   `g1..g5/g10/g11` unmapped, `scroll1/scroll2` inferred, `mouse_settings`
   NOT-A-BINDING, остальное UNPARSED), `whitelist`, `unmapped_assignments`,
   `ok/errors`. Секретные значения (`serialNumber`, `signature`, `hostId`)
   в план не попадают; `serialNumber` даже не читается.
3. `crates/gearport-migrate/src/wal.rs` - подключён в `lib.rs`; исправлены
   ошибки компиляции тестового билдера `test_wal` (мутабельность s0/s1,
   типы salt, заголовок, цепочка checksum кадров от checksum заголовка) и
   два ошибочных тестовых ассерта.
4. `crates/gearport-migrate/src/main.rs` - подкоманда `plan [--db PATH]
   [--json]`, код выхода 0/2; `lib.rs` - новые модули.
5. Unit-тесты (19 новых): varint, чтение схемы/строк, overflow-страницы,
   устройства/профили/маппинг, отсутствие утечек секретов в JSON, не-JSON
   blob, отсутствующая БД, WAL-override committed страницы, `parse_slot`.

## Тесты

`D:\work\gearport\cargo-msvc.cmd test -p gearport-migrate`:
`53 passed; 0 failed` (было 34 + 19 новых).

## Живой прогон

`plan --json` на `%LOCALAPPDATA%\LGHUB\settings.db` (с `-wal`):
`ok: true`, 1 устройство (`g502x_lightspeed`, `MOUSE (lightspeed)`,
`signature` замаскирован), 1 профиль `PROFILE_NAME_DEFAULT`, 27 assignments
(8 verified G6..G9, 4 inferred scroll, 14 unmapped, 1 settings), 0
unmapped_assignments. Совпадает с `tools/migrate_plan.py` по количествам.
`sha256sum -c` до/после: `settings.db` и `settings.db-wal` без изменений
(read-only). Подстроки `serial`, `hostid`, `password`, `credential`,
`api_key`, `email` в JSON-выводе: 0 совпадений.

## Коммит

`wave6: wp7-migrate-plan-rust` - `crates/gearport-migrate/src/{plan.rs,
sqlite_ro.rs,wal.rs,lib.rs,main.rs}`, этот отчёт.
