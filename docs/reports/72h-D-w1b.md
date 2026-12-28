# 72h-D-w1b: WP7 - подкоманда `openlogi migrate apply --sandbox <dir>`

Дата: 28.12.2026. Ветка: `wave10/w1`, worktree `D:\work\gearport-wt\w1`.
Зона: `crates/openlogi-cli/src/cmd/migrate.rs`.

## Что сделано

Подкоманда `migrate apply` в `MigrateCmd`. Единственная точка записи в
группе `migrate` - и она пишет только в песочницу.

1. `MigrateCmd::Apply(ApplyArgs)` - новая ветка в `MigrateCmd`;
   `apply_cmd` диспатчится из `MigrateCmd::run`.

2. `ApplyArgs` (поверхность CLI, контракт §1.3):
   - `--plan <FILE>` (обяз.) - путь к `MigrationPlan` JSON (схема §3);
   - `--sandbox <DIR>` (обяз.) - папка песочницы, куда применяется план;
   - `--force` - применять просроченный план;
   - `--max-age <H>` - лимит возраста плана (по умолчанию 24 ч);
   - `--json` - машиночитаемый вывод.

3. `apply_cmd`:
   - вызывает `gearport_migrate::sandbox::apply_sandbox(plan, sandbox, opts)`;
   - при успехе печатает `ApplyReport` (`written[]`/`skipped[]`/`failed[]`,
     счётчики, статус `verify` и что `rollback` доступен из бэкапов);
   - затем вызывает `verify_sandbox(sandbox)` и печатает `VerifyReport`
     (`checked`, `mismatches`, статус);
   - коды выхода по контракту §7:
     - `0` - успех;
     - `2` - план не найден/невалиден/пересекается с реальным конфигом;
     - `4` - просроченный план (без `--force`);
     - `5` - частичная запись (нужен явный `rollback`);
     - `6` - `verify`/`rollback` дал расхождение `sha256`;
   - если `apply` успешен, но `verify` не `ok` - возвращается код 6.

4. `render_apply` / `render_verify` - чистые функции рендера: `--json`
   даёт JSON формы `ApplyReport`/`VerifyReport`, иначе - компактное текстовое
   сводка с статусом `verify` и пометкой `rollback`. Текст печатает
   вызывающий код, поэтому тесты утверждают его без обращения к терминалу.

5. Гарантии песочницы (из `gearport-migrate`, наследуются как есть):
   запись строго внутри `--sandbox`; пути целей разрешаются только внутри;
   пересечение с `%LOCALAPPDATA%\LGHUB|Logitech`, `~/.config/gearport|openlogi`
   и `~/.logitechgame` - ошибка до записи; источники (`settings.db`,
   `profiles\*.xml`) не читаются. Реальные конфиги `apply` не трогает.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli` - 254/254 зелёные,
  29 в `cmd::migrate::tests`. Покрывающие `apply`:
  - `migrate_apply_is_wired_into_the_command_tree`;
  - `migrate_apply_defaults_are_the_contract_surface` (`force=false`,
    `max_age=24`);
  - `migrate_apply_accepts_force_max_age_and_json`;
  - `migrate_apply_requires_plan_and_sandbox`;
  - `migrate_apply_help_discloses_the_flags`;
  - `render_apply_human_shows_counts_and_rollback_status`;
  - `render_apply_json_is_contract_shaped` (`kind=gearport-sandbox-apply-report`,
    `schema_version=1`);
  - `render_apply_reports_partial_failure` (код 5, статус `verify: FAILED`);
  - `render_verify_lists_mismatches_and_exit_code` (код 6);
  - `apply_run_writes_targets_verifies_and_is_idempotent` - запись целей,
    `.gearport/apply-state.json` + `apply-report.json`, идемпотентный повтор;
  - `apply_run_reports_expire_exit_four` (код 4, песочница не создана);
  - `apply_run_on_a_missing_plan_reports_exit_two` (код 2);
  - `apply_run_on_an_invalid_plan_reports_exit_two` (код 2).
- `D:\work\gearport\cargo-msvc.cmd clippy -p openlogi-cli --all-targets` -
  0 warning'ов в `openlogi-cli`. Оставшиеся 10 warning'ов - в крейте
  `gearport-migrate` (зависимость, вне зоны задачи).
- `D:\work\gearport\cargo-msvc.cmd fmt -p openlogi-cli -- --check` - 0
  диффов в `migrate.rs`.

## Ограничения

- `apply` - только песочница (`gearport-migrate::sandbox`). Операции над
  реальными целевыми конфигами (материализация вне песочницы, бэкап по
  `plan.backup[]` и `--dry-run`) - за рамками WP7 (контракт §1.3, §6).
- Подкоманды `verify` и `rollback` в `MigrateCmd` пока не выведены
  отдельными пунктами; их логика (`verify_sandbox`/`rollback_sandbox`)
  уже в `gearport-migrate::sandbox` и покрыта тестами там, а `apply`
  печатает статус `verify` сразу после записи.

## Как откатить

`git revert <commit>` - правка замкнута в `crates/openlogi-cli/src/cmd/migrate.rs`
(новая ветка `Apply` + `apply_cmd` + рендеры + тесты), новых зависимостей
не добавлял.