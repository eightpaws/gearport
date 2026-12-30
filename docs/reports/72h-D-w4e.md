# 72h-D-w4e: WP7 - песочница применения MigrationPlan на Rust (gearport-migrate)

Дата: 2026-12-28. Ветка: `wave8/w4`, worktree `D:\work\gearport-wt\w4`.

## Что сделано

1. `crates/gearport-migrate/src/sandbox.rs` (~1600 строк) - Rust-двойник
   `tools/sandbox_apply.py` (контракт `docs/specs/migrate-contract.md` §3,
   §5-§7):
   - `validate_plan(&Value) -> Vec<String>`: проверка плана по схеме §3 -
     `kind = "gearport-migration-plan"`, `schema_version = 1`, обязательные
     верхнеуровневые поля, `additionalProperties: false` (белый список
     8 ключей), `source.id ∈ {ghub, lgs}`, уникальность `items[].id`,
     `sha256` по маске `[0-9a-f]{64}`, допустимые `source_ref.kind`,
     `target.kind`, `crosschecks[].name`;
   - `resolve_target(sandbox, rel)`: цель - только относительный путь
     внутри песочницы; абсолютный путь, `~` и `..`-выход наружу -
     ошибка (`BadTarget` / `OutsideSandbox`) до записи;
   - `ensure_sandbox(dir, forbidden)`: создание песочницы и защита от
     пересечения с реальными конфиг-каталогами (`%LOCALAPPDATA%\LGHUB`,
     `%LOCALAPPDATA%\Logitech`, `~/.config/gearport|gearport`,
     `~/.logitechGAME`) - ошибка `Overlap` до создания каталогов;
     `forbidden` подменяем для тестов;
   - `apply_sandbox(plan_file, dir, options)`: бэкап существующих целей
     байт-в-байт (или `.absent`-маркер), запись целевых файлов,
     `.gearport/apply-state.json` + `.gearport/apply-report.json`;
     идемпотентен по `plan_sha256` + `status == "applied"` (повторный
     apply - `skipped[]`, файлы не трогаются); возраст плана
     `built_at` <= `max_age_hours` (по умолчанию 24 ч), иначе
     `Expired` (обход через `force`);
   - `verify_sandbox(dir)`: файлы на месте, `sha256` совпадает с
     состоянием, содержимое - валидный JSON; расхождение - `Mismatch`,
     код 6;
   - `rollback_sandbox(dir)`: восстановление байт-в-байт из бэкапов
     песочницы (без обращения к источникам), удаление файлов,
     созданных планом; сверка `sha256` бэкапа после восстановления;
   - `demo_plan()`, `default_sandbox_dir()` (`%TEMP%\gearport-sandbox-wp7`),
     `SandboxError::exit_code()` - коды выхода по §7 контракта:
     0 (успех), 2 (нет плана / невалидный / пересечение / путь),
     4 (просроченный план), 5 (частичная запись, нужен rollback),
     6 (несоответствие при verify);
   - источники (G HUB `settings.db`, LGS `profiles\*.xml`) не читаются -
     песочница работает только с планом и папкой;
   - никаких секретов в отчётах: только пути, хэши, статусы.

2. `crates/gearport-migrate/src/lib.rs`: подключён `pub mod sandbox;`.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-migrate` -
  73/73 тестов зелёные, из них 19 в `sandbox::tests`:
  валидация плана (демо-план, невалидные kind/source/sha/duplicate/
  лишнее поле), разрешение путей (абсолютный, `~`, `..`, внутренний
  `..`), защита от пересечения с конфигами, apply (запись целей,
  состояние, отчёт), идемпотентность повторного apply, verify (ок
  + обнаружение порчи), просроченный план (код 4, обход `force`),
  дубли целей (код 2), rollback (байт-в-байт + удаление созданного),
  rollback без apply, `.absent`-маркеры, ISO-8601 roundtrip с
  офсетами, имя каталога песочницы по контракту.
- `D:\work\gearport\cargo-msvc.cmd clippy -p gearport-migrate
  --all-targets` - 0 ошибок, 0 warning'ов в `sandbox.rs`
  (оставшиеся 23 warning'а - существующие в `main.rs`, `plan.rs`,
  `sqlite_ro.rs`, не входили в зону задачи).

## Ограничения

- Цели плана - файлы внутри песочницы; операции над реальными
  конфигами намеренно не выполняются (это работа `apply` вне WP7).
- `plan_sha256` считается от байтов файла плана; переписанный с
  тем же смыслом, но иначе отформатированный план - новый `plan_sha256`.

## Как откатить

`git revert <commit>` - модуль самодостаточен (`lib.rs` +1 строка,
новый файл `sandbox.rs`), зависимостей не добавлял.