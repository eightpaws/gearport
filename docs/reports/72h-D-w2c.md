# 72h-D-w2c: WP7 — `gearport migrate plan --source ghub|lgs`

Дата: 28.12.2026. Ветка: `wave15/w2`, worktree `D:\work\gearport-wt\w2`.
Зона изменения: `crates/gearport-cli/src/cmd/migrate.rs`.

## Что сделано

Подкоманда `gearport migrate plan` расширена флагом `--source ghub|lgs`
(по умолчанию `ghub`) в `crates/gearport-cli/src/cmd/migrate.rs`:

- `PlanSource` (`Ghub | Lgs`, `clap::ValueEnum`): планирование всегда
  из одного источника; `both` для `plan` не допустимо (в отличие от
  `detect`, где `Source::Both` — режим зондирования). Неизвестное значение
  отвергается парсером на входе.
- `plan_cmd` — диспетчер: `(--source ghub)` -> `gearport_migrate::plan::plan`
  над `%LOCALAPPDATA%\LGHUB\settings.db` (прежнее поведение, код 0/2);
  `(--source lgs)` -> `gearport_migrate::lgs_plan::plan_lgs` над
  `%LOCALAPPDATA%\Logitech\Logitech Gaming Software` (дефолт резолвится
  `default_lgs_dir`), код 0 при пустых `diagnostics.errors`, иначе 2
  (§7: источник не найден / каталог LGS отсутствует). `--db` переиспользован
  как путь к исходнику для обоих источников.
- `render_lgs_plan`: человекочитаемая сводка (версия LGS из реестра,
  количество и разбивка `items[]` по `target.kind`, ошибки/заметки) и
  `--json` — форма §3 как есть (`plan.to_json()`); диагностика в
  JSON-режиме дублируется в stderr (в план §3 не входит,
  `additionalProperties: false`).
- Функция `default_lgs_dir()` — дефолтный LGS-каталог; код 1 при
  отсутствии `LOCALAPPDATA` (как и для `default_settings_db`).

Тесты (8 новых/обновлённых, в `migrate.rs`): дефолт `ghub`;
`--source lgs --db … --json` разбор; неизвестный источник и `both`
отвергаются; `--help` раскрывает `--source`; end-to-end LGS на
минимальном валидном каталоге (код 0, `source.id=lgs`,
`kind=gearport-migration-plan`, форма проходит `sandbox::validate_plan`
с 0 ошибок); отсутствующий каталог -> код 2; человекочитаемый рендер
с версией/счётчиками/ошибками.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-cli` — 278/278
  тестов зелёные (включая 8 новых в `cmd::migrate::tests`).
- `migrate_plan_lgs_run_builds_a_valid_plan_and_exits_zero` — план
  валиден по `sandbox::validate_plan`, `đã` ни один файл не создан.
- Реальный прогон на этом ПК (read-only): `gearport migrate plan
  --source lgs` — LGS 9.04.49, 122 элемента (1 autostart, 2
  backlight, 38 binding, 6 dpi, 65 macro, 10 profile), код 0;
  `migrate plan --source lgs --db C:/no/such/lgs` — код 2;
  `migrate plan` (дефолт ghub) — код 0, `settings.db` 90112 B;
  `--source both` — отказ парсера (`possible values: ghub, lgs`).
- `cargo fmt`: `migrate.rs` чист (отформатирован через `rustfmt
  --edition 2024`); предсуществующий дрейф в `diag/mouse_buttons.rs`,
  `lib.rs`, `main.rs` не тронут (вне зоны).
- `cargo clippy -p gearport-cli --all-targets` без `-D warnings` —
  0 ошибок в `gearport-cli`; -D-warnings падает на предсуществующих
  ошибках `gearport-migrate` (`plan.rs`, `sqlite_ro.rs`), проверено
  на чистом дереве (`git stash` — тот же набор).

## Коммит

`wave15: cli-migrate-source` — `crates/gearport-cli/src/cmd/migrate.rs`,
`docs/reports/72h-D-w2c.md`.