# wave10-review

Ревью волны 10: диапазон `e12cc2f6..828922e9`. Задачные коммиты:
`00da9911` (g710-write-plan), `be2f8187` (g710-code-review),
`3ae33fe2` (cli-migrate-apply), `7019dcdd` (spec-consistency),
`f29a2701` (devinfo-extension), `099476d9` (devinfo-live-fixes),
`658cb5f6` (ci-check) + 8 merge (`a0655293`, `bce27c98`, `cfc6bb99`,
`e32d79a6`, `b70095e2`, `6b8cdcf7`, `3c3e58bd`, `828922e9`).
Итого 18 файлов, +2400/-96. Код волны - только
`crates/openlogi-cli` (`cmd/migrate.rs` +97/-8, `cmd/devices.rs` +108/-14,
`cmd/diag/features.rs` +69/-12) и `scripts/ci-check.cmd` (+65); остальное -
документация, спеки, отчёты 72h. Проверено 2026-12-28 в `wave11/w5`
(`D:\work\gearport-wt\w5`); сборка и тесты - только
`D:\work\gearport\cargo-msvc.cmd`.

## Состав волны

| коммит | что | файлы |
|---|---|---|
| `00da9911` | `docs/specs/g710-write-plan.md`, `g710-hidpp10-ids.md` | +2 |
| `be2f8187` | `docs/reports/g710-code-review.md` | +1 |
| `3ae33fe2` | `migrate apply` в CLI + тесты | 2 |
| `7019dcdd` | спеки: lgs-settings, g502x-live-checklist, fixtures-replay, ... | 5 |
| `f29a2701` | `docs/specs/devinfo-extension.md`, спецификация - +668 строк | 2 |
| `099476d9` | `features.rs`: `online_candidates` как единый источник; `devices.rs`: `battery` | 3 |
| `658cb5f6` | `scripts/ci-check.cmd` | 1 (+ `wave9-review.md`) |
| `828922e9` | граница: merge `wave10/w8` | - |

## Проверка (фактические прогоны, сегодня)

Полный гейт `scripts\ci-check.cmd` (все шаги через
`D:\work\gearport\cargo-msvc.cmd`, тулчейн `stable` = 1.101), 2026-12-28:

| шаг | результат |
|---|---|
| `[1/4] cargo fmt --all -- --check` | КРАСНЫЙ: диффы в 13 файлах - `gearport-legacy/*`, `gearport-migrate/{plan,sandbox,sqlite_ro,wal}.rs`, `openlogi-cli/{lib.rs,cmd/diag/mouse_buttons.rs}`, `openlogi-core/gaming.rs` |
| `[2/4] cargo check --workspace` | зелёный |
| `[3/4] cargo test -p openlogi-core -p gearport-qa -p gearport-migrate -p gearport-legacy -p openlogi-cli` | зелёный |
| `[4/4] cargo clippy -p <8 пакетов> --all-targets -- -D warnings` | КРАСНЫЙ: `gearport-migrate` - 10 ошибок в lib + 16 в lib-test (`too_many_lines` `plan.rs:391`, `collapsible_if`, `manual_let_else`, `cast_possible_truncation`, `&PathBuf`) |
| `CI-CHECK FAILED` | общий код 1 |

Причины и атрибуция:

- Красный fmt/clippy - файлы, не тронутые волной 10 (все в `gearport-migrate`,
  `gearport-legacy`, части `openlogi-cli`/`openlogi-core`). Это дрейф
  тулчейна: `stable` не закреплён (`rust-toolchain.toml` = канал `stable`,
  CI-воркфлоу `dtolnay/rust-toolchain@stable`), а rustfmt 1.12 (стиль 2024) и
  новый набор линтов 1.101 переформатировали/перелинтовали код эпохи волн 6-8.
  Утверждения `CI-CHECK OK` в отчётах 72h (в т.ч. `72h-C-w3d`) на
  текущем тулчейне не воспроизводятся и устарели.
- Собственный код волны чист: `clippy -p openlogi-cli --all-targets --
  -D warnings --no-deps` = 0; `test -p openlogi-cli` = 259/259 зелёный
  (включая `migrate_apply_accepts_force_max_age_and_json`,
  `apply_run_reports_expire_exit_four`,
  `an_offline_paired_row_carries_no_battery_reading`); `online_candidates`
  определён один раз - `cmd/diag.rs:116`; `sections()` (`features.rs:67`)
  и тестовый `online()` (`features.rs:381`) зеркалят его поведение без
  собственного дублирования логики.
- `3ae33fe2` (apply): коды 0/2/4/5 в `apply_cmd` (`migrate.rs:135-174`)
  соответствуют §7; `plan.rs` не расходится - `verify_sandbox` вызывается и
  отдаёт 6 при `!ok`.

## Находки

### CRITICAL - нет

Ни утечек секретов, ни порчи данных, ни обходов песочницы в коде волны.
Скан диффа `e12cc2f6..828922e9` по `password|secret|api[_-]?key|token|
authorization|bearer|BEGIN ... PRIVATE|AKIA|ghp_|github_pat|sk-|xox...`:
ничего; `authorization` - только имя поля и заголовка в спеках
(`lgs-settings.md`, `ipc.rs`). Числовые ID - идентификаторы устройств
и фич, не секреты.

### HIGH

1. **Гейт на HEAD красный (fmt + clippy), хотя сам гейт - артефакт
   волны.** `scripts/ci-check.cmd` (новое из волны) при прямом прогоне
   даёт `CI-CHECK FAILED`, код 1. Причина - дрейф `stable`
   (1.101/rustfmt 1.12) против кода волн 6-8; файлы не из этой волны, но
   блокируют любой PR и любой локал-гейт. Нужна фиксация тулчейна
   (`rust-toolchain.toml`/`rustup override`) или разовый пер-формат +
   `#[expect]`/фиксы под 1.101. Это общая проблема репозитория, но чинить
   надо до волны 11, иначе каждый следующий порт имеет красный гейт из
   коробки.

### MEDIUM

1. **Дрейф контракта `--force`/`--refresh` в `migrate apply`
   (`3ae33fe2`).** Контракт (`docs/specs/migrate-contract.md` §1, строки
   29-32) определяет два флага: `--refresh` (не проверять `--max-age`,
   код 4 не срабатывает) и `--force` (применять план с ПУСТЫМ
   `items[].sha256`, факт - в `ApplyReport`). Реализация
   (`crates/openlogi-cli/src/cmd/migrate.rs:63-65`) отдаёт только
   `--force`, но с семантикой `--refresh` (просроченный план); путь
   «применить план с пустыми хэшами» не реализован - `validate_plan`
   (`sandbox.rs:419`) всегда требует `sha256`. Имя и смысл флага
   конфликтуют с владельцем решения; код и `72h-D-w1b` ссылаются на
   контракт, но по имени и смыслу флага с ним расходятся.
2. **`apply` при `Err(verify)` отдаёт 0.** `migrate.rs:147-165`: если
   `verify_sandbox` вернул `Err` (не `false`), ошибка уходит в eprintln
   (`verify: {e}`), `verify` становится `None`, и код 0 не меняется;
   контракт §7 обещает 6 при рассогласовании.
   Достижимо только если состояние повреждается сразу после успешного
   apply - низкая вероятность, но путь не закрыт.

### LOW

- `Cargo.toml:47` `description` в `[workspace.package]` - предупреждение
  `unused_workspace_package_fields` (1.101), не блокирует.

## Итог

- Код волны (`openlogi-cli`, `ci-check.cmd`) безопасен и тесты
  зелёные (259/259); утечек секретов в диффе нет.
- Гейт на HEAD красный - не из-за кода волны, а из-за дрейфа
  `stable`; но чинить обязательно до волны 11 (это блокирует весь
  пайплайн).
- Контракт `--force`/`--refresh` надо согласовать: переименовать
  `--force` в `--refresh` и/или реализовать «план без хэшей», иначе
  новая волна наследует противоречие.

## Рекомендация для волны 11

1. Зафиксировать тулчейн (`rust-toolchain.toml` = конкретная версия)
   и один раз пер-форматировать + игнор-листнуть линты 1.101 под
   `stable`.
2. Переименовать `--force` -> `--refresh` в CLI (или поменять
   контракт §1), синхронно в `72h-D-w1b` и отчёты.
3. Закрыть путь `verify Err` -> код 6.