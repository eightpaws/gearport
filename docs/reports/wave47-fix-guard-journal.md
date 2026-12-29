# Волна 47 — фикс порядка журнала в `gearport guard` (HIGH-1, HIGH-2, F-4)

Дата: 29.12.2026 (RTZ 2). Ветка `wave47/w3`, worktree `D:\work\gearport-wt\w3`.

Исправлены находки:

- **HIGH-1** (`docs/reports/wave46-guard-bug-audit.md`): `apply` выбрасывал
  частичный журнал при сбое в середине политики — поле `ApplyError.journal`
  терялось в `map_err`, реестр оставался изменённым без журнала для отката.
- **HIGH-2** (там же): журнал писался ПОСЛЕ изменения реестра; сбой записи
  (`%PROGRAMDATA%`/`%LOCALAPPDATA%` недоступны) оставлял изменённый реестр
  без снимка — прямое нарушение §9.4 спеки.
- **F-4** (`docs/reports/bugs-wave46-1-cli.md`): та же проблема в порядке —
  реестр писался до журнала.

Побочно закрыт **MED-3** (неатомарная запись журнала).

## Что изменено

### `crates/gearport-guard/src/apply.rs`

Добавлены двухфазные примитивы (старый `apply_policy` не тронут — он
остаётся для совместимости):

- `plan_policy` — фаза снимка: только `get` по всем значениям политики,
  журнал `RollbackJournal` строится целиком, реестр не пишется. Сбой
  `get` → ошибка без записи (применять нечего).
- `commit_policy` — фаза записи: `set` по всем значениям политики. Сбой
  на середине даёт частичные изменения, но журнал плана уже существует —
  `rollback_journal` восстанавливает EXACT-снимок.

### `crates/openlogi-cli/src/cmd/guard.rs`

Порядок `apply --confirm` перестроен (§9.4):

1. `plan_policy` — снимок старых значений (только чтение).
2. `write_journal` — журнал на диск, атомарно: `save` пишет в
   `guard-journal.json.tmp` и делает `rename` ( MED-3); сбой записи
   журнала → команда падает, реестр НЕ тронут.
3. `commit_policy` — запись целевых значений. Сбой на середине →
   ошибка ведёт к `rollback` с указанием пути уже записанного журнала
   (HIGH-1: частичный журнал больше не теряется — он и на диске, и
   назван в сообщении).

CLI-интерфейс (флаги, подкоманды) не изменён.

## Тесты

`crates/gearport-guard/src/apply.rs`:

- `plan_read_failure_produces_no_journal` — сбой `get` даёт ошибку,
  бэкенд не меняется.
- `commit_failure_midway_is_rolled_back_from_earlier_journal` — сбой
  `set` на середине; откат по раннему журналу восстанавливает EXACT.

`crates/openlogi-cli/src/cmd/guard.rs`:

- `journal_write_failure_leaves_registry_untouched` — сбой записи
  журнала (нет писабельных кандидатов): `set` не вызван ни разу,
  реестр не тронут (HIGH-2, F-4).
- `partial_apply_failure_points_at_written_journal` — сбой на середине
  `set`: ошибка ведёт к `rollback`, журнал на диске полон, откат
  восстанавливает «нет» (HIGH-1).
- `apply_confirmed_then_rollback_restores_exact_snapshot` — полный
  цикл: apply → повторный apply (журнал перезаписан, снимок
  фиксирует промежуточное состояние) → rollback EXACT.
- `journal_save_is_atomic_temp_then_rename` — после `save` нет
  временного файла, финальный путь валиден, перезапись работает.

## Верификация

`cargo-msvc.cmd test -p gearport-guard -p openlogi-cli`:

- `gearport-guard` (lib): 19 passed, 0 failed (было 17 + 2 новых).
- `openlogi-cli` (lib): 445 passed, 0 failed (было 441 + 4 новых).
- `cargo-msvc.cmd clippy -p gearport-guard -p openlogi-cli --all-targets
  -- -D warnings`: чисто.

CLI-интерфейс (`guard status/apply/rollback`, флаги `--deny`, `--json`,
`--journal`, `--confirm`) не изменён.

## Предложенные изменения направляющих

В `.agents/rules/` или `AGENTS.md` имеет смысл зафиксировать инвариат:
«журнал отката пишется на диск до изменения состояния; сбой записи
журнала = состояние не тронуто» - как правило для всех команд,
меняющих системное состояние (реестр, конфиги). Сейчас это вытекает
только из спеки `vendor-autoinstall-block.md` §9.4.