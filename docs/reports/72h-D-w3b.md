# Отчёт 72h-D-w3b: формат и clippy — `gearport-cli/src/cmd/receiver*.rs`, `gearport-migrate/**`

Дата: 28.12.2026. Ветка: `wave22/w3`. Коммит: `wave22: cli-fmt-clippy`.

## Сделано

### 1. `cargo fmt -p gearport-cli -p gearport-migrate`

Отформатированы 8 файлов (все в зоне задачи):

- `crates/gearport-cli/src/cmd/receiver.rs`
- `crates/gearport-migrate/src/{convert,lgs_plan,plan,rollback_manifest,sandbox,sqlite_ro,wal}.rs`

Итоговая проверка `fmt -- --check` — чисто (exit 0).

### 2. `cargo clippy --all-targets -- -D warnings` — исправлено 18 diagnostics

Все ошибки были в `gearport-migrate` (lib + lib-test + bin):

| Файл | Lint | Исправление |
|---|---|---|
| `convert.rs:155` | `unnecessary_to_owned` | `get(&button.to_string())` → `get(button)` |
| `plan.rs:391` | `too_many_lines` (178/100) | `plan()` разделён на `device_plans()` и `profile_plans()`; поведение и порядок ошибок сохранены |
| `plan.rs:429` | `assigning_clones` | `plan.tables_used = used.clone()` → переносит `used` после проверки `has_data` |
| `plan.rs:449` | `single_match_else` | `match … { Ok/Err }` → `let Ok(doc) = … else { … }` |
| `plan.rs:503` | `map_unwrap_or` | `.map(…).unwrap_or_default()` → `.map_or_default(…)` |
| `plan.rs:668` | `ptr_arg` (тест) | `&PathBuf` → `&Path` |
| `sqlite_ro.rs:123,146,165` | `collapsible_if` (×5) | вложенные `if`/`if let` схлопнуты в `if … && …`/let-цепочки (edition 2024) |
| `sqlite_ro.rs:161` | `manual_let_else` | `match` с `continue` → `let … else { continue }` |
| `sqlite_ro.rs:471,478,480,553,557` | `cast_possible_truncation` (×5) | `#[expect(clippy::cast_possible_truncation, reason = "test schema sizes are fixed and small")]` на `build_table_page`/`build_db` (тестовый b-tree builder, усечение исключено по построению); `#[expect]` вместо `#[allow]` — требование `allow_attributes*` |
| `main.rs:114` | `single_match_else` (bin) | `match db { Some/None }` → `if let … else` |

Замечание: `#[expect]` выбран вместо `#[allow]`, поскольку `allow_attributes`/`allow_attributes_without_reason` запрещают голый `allow`; `#[expect]` дополнительно ловит устаревшие подавления.

### 3. Оставшиеся ошибки clippy — вне зоны, не тронуты

`gearport-cli` не проходит `clippy -D warnings` целиком из-за трёх `expect_used` в
`crates/gearport-cli/src/cmd/devices.rs:154,161,168` (`serde_json::to_value(...).expect("...")`).
Это вне зоны задачи (`cmd/receiver*.rs`); файлы вне зоны не редактировались.
`receiver.rs` и весь `gearport-migrate` — чисты.

## Проверено

- `cargo fmt -p gearport-cli -p gearport-migrate -- --check` — exit 0.
- `cargo test -p gearport-migrate -p gearport-cli` — все тесты зелёные:
  - `gearport-migrate`: 103 passed, 0 failed.
  - `gearport-cli`: 311 passed, 0 failed.
- `cargo clippy -p gearport-migrate --all-targets -- -D warnings` — чисто (в
  подтверждение: до правок 17 ошибок в lib+lib-test и 1 в bin).
- Пробелы/путь `docs/reports/` — отчёт ниже.

## Итог

Зона задачи (`receiver*.rs`, `gearport-migrate/**`) прошла fmt и clippy
`-D warnings` полностью; тесты зелёные. Единственный красный кусок `gearport-cli`
— `devices.rs` — вне зоны и оставлен как есть (для отдельной задачи).