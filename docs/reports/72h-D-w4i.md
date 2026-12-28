# 72h-D · WP7: rollback_manifest - журнал отката песочницы

Дата: 2026-12-28 · Ветка: `wave16/w4` (worktree `D:\work\gearport-wt\w4`)

## Что сделано

1. `crates/gearport-migrate/src/rollback_manifest.rs` - новый модуль:
   журнал отката применения песочницы (`.gearport/manifest.json`).
   - `RollbackManifest` / `ManifestEntry` (`kind`, `schema_version`,
     `plan_sha256`, `sandbox`, `created_at`, `status`, `entries[]`);
     на каждый пункт плана: `id`, `status`, `target` (относительный путь),
     `sha256` записанного содержимого, `was_absent`, `backup`,
     `backup_sha256`.
   - `write_manifest` / `read_manifest` - запись и чтение; `read_manifest`
     валидирует `kind`, `schema_version` и что все пути целей остаются
     внутри песочницы (те же правила, что у `apply`: относительный путь,
     без `..`/`~`/абсолютных).
   - `rollback(sandbox)` - откат по журналу: байт-в-байт из бэкапа,
     сверка `sha256` с `backup_sha256`, удаление целей, которые
     отсутствовали (`was_absent`); пишет `rolled_back` и в
     `apply-state.json`, и в журнал; повторный откат идемпотентен
     (пустой успешный отчёт); `failed`-пункты пропускаются.
   - Статусы: `applied` / `partial` / `rolled_back`; ошибки -
     `SandboxError::MissingManifest` (код 2), `SandboxError::BadManifest`
     (код 2), рассогласование бэкапа - код 6 через `RollbackReport`.
2. `src/sandbox.rs` - интеграция:
   - `apply_sandbox` после записи состояния пишет `manifest.json`
     (журнал из фактических `state_items`);
   - `rollback_sandbox` синхронизирует статус журнала
     (`rollback_manifest::sync_status`); песочницы без `manifest.json`
     не ломает (no-op);
   - `SandboxError` дополнен `MissingManifest` / `BadManifest`;
     вспомогательные функции (`read_state`/`write_state`,
     `sha256_file`/`sha256_bytes`, `resolve_target`, `now_epoch`) и
     `StateFile`/`StateItem` стали `pub(crate)`; источники не читаются,
     запись - строго внутри песочницы.
3. `src/lib.rs` - `pub mod rollback_manifest;`.

## Чем проверено

- `cargo-msvc.cmd test -p gearport-migrate`: 100/100 тестов, 0
  провалено (6 новых тестов модуля: apply пишет журнал с путями и
  хэшами; откат по журналу восстанавливает байты и удаляет созданные;
  идемпотентность отката; ошибка без журнала; отказ читать журнал с
  чужим `kind`/`schema_version`/путём вне песочницы; `sync_status`
  no-op без журнала).
- `cargo-msvc.cmd clippy -p gearport-migrate --all-targets -- -D
  warnings`: для `rollback_manifest.rs` и правок `sandbox.rs` - 0
  ошибок. 19 ошибок в базовом состоянии (HEAD) - в `convert.rs`,
  `plan.rs`, `sqlite_ro.rs` (свежие линты rust 1.101), вне зоны WP7;
  подтверждено сравнением со `git stash` - мой дифф не добавляет
  ни одной новой ошибки.
- Зона соблюдена: изменены только `crates/gearport-migrate/**`;
  ветка не менялась, пуш/мерж не выполнялись; секреты не читались и
  не логировались (журнал содержит только пути, хэши и статусы).

## Коммит

`wave16: migrate-rollback` - `crates/gearport-migrate/src/rollback_manifest.rs`
(новый), `crates/gearport-migrate/src/sandbox.rs`,
`crates/gearport-migrate/src/lib.rs`, `docs/reports/72h-D-w4i.md`.