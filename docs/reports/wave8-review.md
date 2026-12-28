# wave8-review

Ревью волны 8: диапазон `d9094b76..69b52821` (16 коммитов, 8 из них задачи
волны + 8 merge-коммитов `wave8/w1..w10`), 23 файла, +3758/-28.
Проверено 2026-12-28 в `wave9/w5` (`D:\work\gearport-wt\w5`), Сборка и
тесты - только `D:\work\gearport\cargo-msvc.cmd`.

## Состав волны

- `f8fe56a1` wave8/w10 - `migrate-sandbox-rust`: `gearport::migrate`
  `plan.rs` → `sandbox.rs` (1587 строк, 20 тестов).
- `a9994fae` - `cli-migrate`, `migrate.rs` +169: `plan` подкоманда.
- `86ccc708` - `diff-rawhid`: `tools/differential_runner.py` (+295) и
  `tools/tests/test_differential_runner.py` (+261).
- `2d7508e3` - `tools-audit-fixes` (4 строки `ghub_probe.py`).
- `0c95e461` - `legacy-encode`: `gearport-legacy/src/encode.rs` (+231),
  `replay.rs`, `game_mode.rs`.
- `c8d59ad1` - `wp1-fuzz-parser`: `gearport-qa/src/fuzz.rs` (+248).
- `1078f02b` - `legacy-import-map`: `docs/specs/legacy-import-map.md`.
- `cd7c157d` - `review-wave7`: документ.

## Проверка (фактические прогоны, сегодня)

| Команда | Результат |
|---|---|
| `cargo check --workspace --locked` | OK |
| `cargo test -p gearport-migrate` | 73 passed (в т.ч. 20 `sandbox`) |
| `cargo test -p gearport-legacy` | 43 + 3 doc passed |
| `cargo test -p gearport-qa` | 35 passed |
| `cargo test -p openlogi-cli` | 241 passed (фильтр `migrate`: 16) |
| `python tools/tests/test_differential_runner.py` | 27 OK |
| `cargo clippy -p gearport-legacy -p gearport-qa --all-targets -D warnings` | чисто |
| `cargo clippy -p openlogi-cli --all-targets -D warnings --no-deps` | чисто |
| `cargo clippy -p gearport-migrate --all-targets -D warnings` | 16 ошибок |
| `cargo fmt --check` | красный, см. ниже |
| скан `git diff d9094b76..69b52821` на секреты (15+ шаблонов) | совпадений нет |

Ключевые находки:

1. `gearport-migrate` не проходит `clippy -D warnings` (16 ошибок:
   `plan.rs:391` 175/100 строк, `plan.rs:428` `Clone::clone`,
   `plan.rs:448` `match` для одного паттерна, `plan.rs:496`
   `map(_).unwrap_or_default()`, `plan.rs:661` `&PathBuf` вместо
   `&Path`, `sqlite_ro.rs` 6 `collapsible-if`/`let-else`, 5 `usize→u16/
   u32` кастов). Из-за этого красный и джоба `openlogi-cli`
   (`--all-targets` без `--no-deps`): сам CLI чист, ошибка идёт от
   зависимости. `plan.rs`/`sqlite_ro.rs` - код волны 6, но волна 8
   добавила в тот же крейт `sandbox.rs`, и `rustfmt`-гейт на нём уже
   красный: `cargo fmt --check` линтует ~25 точек в `sandbox.rs`, плюс
   `plan.rs`, `wal.rs`, `sqlite_ro.rs`, `openlogi-cli/devices.rs`,
   `mouse_buttons.rs`, `lib.rs`, `gearport-legacy/backlight.rs`,
   `events.rs`, `openlogi-core/gaming.rs`.
2. `rustfmt`/`clippy`-наследие не закрыто: волна 8 обязана была закрыть
   `M1`/`Z1` из волны 7 (срок 2026-12-30), но новый код не
   отформатирован, а `clippy`-борг не сокращён. Новый `sandbox.rs` сам по себе не
   `clippy`-чист - лишь не является источником новых ошибок.
3. `verify_sandbox`/`rollback_sandbox` (`sandbox.rs:984`, `1043`)
   игнорируют аргумент `dir` и берут базовый путь из
   `state.sandbox` (JSON `apply-state.json`). При юзере, который
   подделает/подменит `apply-state.json`, откат/проверка пойдут по чужому
   пути. Для локального dev-инструмента это средне-критично: стоит
   сверять `dir == state.sandbox` (или не принимать `dir`).
4. Безопасность: `fuzz.rs` - чистая функция без `unsafe`;
   `differential_runner.py` не ходит в сеть; секреты не встречаются;
   `legacy-import-map.md`/`72h-*.md` - документация.

## Итог

- Critical: нет.
- High: `M1`/`Z1` (rustfmt + `clippy` джобы) борг волны 7 не закрыт и
  продлён новым `sandbox.rs`; `cargo fmt --check` и
  `cargo clippy -p openlogi-cli` красные на всем воркспейсе.
- Medium: `verify_sandbox`/`rollback_sandbox` доверяют `state.sandbox`
  из JSON вместо аргумента `dir`.
- Утечек секретов: не обнаружено.

## Рекомендация для волны 9

Начать с `cargo fmt` по наезжающим файлам (в т.ч. `sandbox.rs`), затем
`#[allow(clippy::too_many_lines)]`/разбиение `parse_plan`, уничтожение
кастов `sqlite_ro.rs` - до срока `2026-12-30`.