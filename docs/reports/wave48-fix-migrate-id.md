# Wave48: fix-migrate-id-sandbox (HIGH-1, wave46-3)

Дата: 2026-12-29. Ветка: `wave48/w1`. Зона: `crates/gearport-migrate`
(live.rs, sandbox.rs), `crates/gearport-cli/src/cmd/migrate.rs` (только чтение
в ходе анализа; изменений нет).

## Устранено

HIGH-1 из `docs/reports/bugs-wave46-3-migrate.md`: `item.id` плана не
санитизировался; `sibling_tmp` строил `.tmp`-путь из `id` через
`Path::with_file_name`, который не отбрасывает разделители и `..`. План с
`"id": "..\\..\\..\\evil"` заставлял `apply live` записать файл ВНЕ песочницы,
затем `rename` растягивал его обратно.

## Исправление

Единая точка контроля - `sandbox::is_valid_item_id` (строго `[A-Za-z0-9._-]`,
не пустой, без `..`-подстроки, без разделителей, NUL, пробелов и
управляющих символов):

1. `sandbox.rs`: `extracted_items` отклоняет невалидный `id` с новой явной
   ошибкой `SandboxError::BadItemId` (код 2 по контракту §7 - `exit_code`
   для не-`Expired` остаётся 2). Проверка выполняется ДО `ensure_sandbox`,
   поэтому отказ не создаёт каталог и не имеет побочных эффектов;
   `apply_sandbox` и `apply_live` (оба режима) идут через неё.
2. `live.rs`: `sibling_tmp` дополнительно (a) повторно проверяет `id`
   через `is_valid_item_id` и (b) привязывает путь к закреплённому корню:
   канонический каталог цели обязан канонически лежать внутри
   `canonicalize(dir)`, иначе `OutsideSandbox`.

`validate_plan` не менялась: форма §3 остаётся прежней (проверка `id` там -
лишь непустая строка), чтобы не ломать LGS-построители и их тесты;
безопасность обеспечивается на пути записи (apply`, где `id` реально уходит в
путь файла).

## Тесты

`crates/gearport-migrate/src/sandbox.rs`:

- `apply_rejects_unsafe_item_ids` - `..`, `a/b`, `a\b`, `/abs/path`, `nul\0id`,
  `a b`: `BadItemId`, код 2, каталог песочницы не создан.
- `apply_rejects_empty_item_id` - пустой `id`: код 2, каталог не создан.
- `item_id_charset_is_strict` - стрингенция `is_valid_item_id`.

`crates/gearport-migrate/src/live.rs`:

- `live_rejects_unsafe_item_ids` - тот же набор в живом режиме:
  `LiveError::Sandbox(BadItemId)`, код 2, каталог применения не создан.

## Верификация

- `cargo-msvc.cmd test -p gearport-migrate` - 132 + 5, все зелёные.
- `cargo-msvc.cmd test -p gearport-cli` - зелёные (см. вывод прогона).

## Откат

`git revert` коммита `wave48: fix-migrate-id-sandbox`; затронуты только
`crates/gearport-migrate/src/{sandbox,live}.rs`.