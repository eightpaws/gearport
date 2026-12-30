# Волна 48 — гейты после wave46/47

Дата: 29.12.2026 (RTZ 2). Ветка `wave48/w8`, worktree `D:\work\gearport-wt\w8`.
Сборка и проверка только через `D:\work\gearport\cargo-msvc.cmd`
(`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`).

## Команды

1. `cargo-msvc.cmd fmt --all -- --check`
2. `cargo-msvc.cmd clippy -p gearport-cli -p gearport-migrate -p gearport-legacy
   -p gearport-guard -p gearport-advice -p gearport-desktop -p gearport-core
   --all-targets -- -D warnings`

## Результаты

### fmt

Первый прогон дал 8 расхождений в 2 файлах новых крейтов:

- `crates/gearport-guard/src/apply.rs` (3 точки: 286, 296, 320);
- `crates/gearport-cli/src/cmd/guard.rs` (5 точек: 795, 809, 850, 857, 941).

Это только переформатирование (перенос аргументов `assert_eq!`, `remove`
и вложенных обращений в тесте `journal`), поведение не меняется.
Применено `fmt -p gearport-cli -p gearport-guard` — файлы вне зоны не задеты.
Повторный `fmt --all -- --check` — зелёный.

### clippy

`clippy … --all-targets -- -D warnings` на 7 крейтов: **0 предупреждений,
0 ошибок**, exit 0. Проверены включая тесты/примеры и все зависимости
(`gearport-camera`, `gearport-device`, `gearport-fixture`, `gearport-hid`,
`gearport-hidpp`, `gearport-hook`, `gearport-ipc`, `gearport-ui` и др.).

Правки не потребовались: новые файлы после wave46/47 уже проходят строгий
набор линтов (`pedantic`, `unwrap_used`, `expect_used`, `allow_attributes*`).

## Итог

| Гейт | Результат |
|---|---|
| `fmt --all -- --check` | зелёный (после форматирования 2 файлов) |
| clippy `-D warnings` (7 крейтов, --all-targets) | зелёный, 0 предупреждений |

Файлы изменены только в зоне ветки:
`crates/gearport-guard/src/apply.rs`, `crates/gearport-cli/src/cmd/guard.rs`,
`docs/reports/wave47-gates.md`.