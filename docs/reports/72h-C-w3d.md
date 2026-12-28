# Отчёт WP1 (72h-C-w3d): локальный CI-гейт `scripts/ci-check.cmd` (Windows/MSVC)

Дата: 28.12.2026. Ветка: `wave10/w3` (HEAD `e12cc2f6` = `develop`),
worktree `D:\work\gearport-wt\w3`.

Зона: `scripts/ci-check.cmd` (новый), этот отчёт.

## Что сделано

### 1. Скрипт `scripts/ci-check.cmd`

Локальный гейт, зеркалящий джобы `.github/workflows/ci.yml`, доступные на
Windows-хосте (карта джоб: `.agents/rules/ci.md`). Все сборки идёт через
`D:\work\gearport\cargo-msvc.cmd` (VsDevCmd + `RUSTUP_TOOLCHAIN=
stable-x86_64-pc-windows-msvc`); обёртка не пинится к каталогу, поэтому
скрипт сам делает `cd /d "%~dp0.."` — сборки всегда из этого воркдерева.
Как в CI, все шаги выполняются независимо; возвращаемый код ненулевой,
если хоть один шаг красный.

| # | Шаг | Команда | Зеркало CI |
|---|-----|---------|------------|
| 1 | fmt | `cargo fmt --all -- --check` | `rustfmt` |
| 2 | check | `cargo check --workspace` | `msrv` (check) |
| 3 | test | `cargo test -p openlogi-core -p gearport-qa -p gearport-migrate -p gearport-legacy -p openlogi-cli` | `tests` (окружение) |
| 4 | clippy | `cargo clippy -p <затронутые> --all-targets -- -D warnings` | `clippy (windows)` (точечно) |

Среда как в CI: `RUSTFLAGS=-D warnings`, `CARGO_INCREMENTAL=0`.

Затронутые крейты (шаг 4) — все workspace-пакеты, изменённые веткой
`git diff --name-only master...HEAD`: `openlogi-core`, `gearport-qa`,
`gearport-migrate`, `gearport-legacy`, `openlogi-cli`, `openlogi-agent-core`,
`openlogi-desktop`, `openlogi-ui`. Это affected-тир; полный воркспейс
покрывает шаг 2, точечный clippy — шаги 3–4 как компромисс скорость/полнота
(`.agents/rules/ci.md`).

### 2. Баг обёртки, найденный в процессе (учтён в скрипте)

`cargo-msvc.cmd` каждый раз реинициализирует `VsDevCmd.bat`, из-за чего
`PATH` растёт примерно на 1.4 КБ на каждый вызов обёртки (замер:
2400 → 3858 → 5316 → 6774 байта на 3-й вызов). При четвёртом `call` в той
же сессии `cmd.exe` падает с `Слишком длинная входная строка. Ошибка в
синтаксисе команды.` (EXIT=255). Обход: каждый шаг запускается через
отдельный дочерний `cmd /c` — тогда окружение не накапливается. Проверено:
4 последовательных `call %MSVC% --version` — первый три ОК, четвёртый
падает; 4 свежих `cmd /c` — все ОК.

## Результат прогона (полный, логи: `…/scratch/ci-check-w3-run4.log`)

| Шаг | Итог |
|-----|------|
| 1. fmt | 🔴 **66 диффов** в 14 файлах |
| 2. check --workspace | 🟢 OK (только манифест-предупреждения cargo: `description`, `openlogi-permissions`) |
| 3. test (5 крейтов) | 🟢 **925 passed, 0 failed** (включая док-тесты) |
| 4. clippy (8 крейтов) | 🔴 **`gearport-migrate`: 10 ошибок (lib), 16 (lib test)**; остальные 7 крейтов чисты |

Итог скрипта: `CI-CHECK FAILED`, `EXIT=1` (шаги 1 и 4 красные).

### Детали красного

**fmt: 66 диффов в 14 файлах** (rustfmt 1.12.0-stable, `max_width=100`):

- `gearport-legacy` (7): `backlight.rs`, `error.rs`, `events.rs`×2,
  `led.rs`, `mapping.rs`, `record.rs`;
- `gearport-migrate` (45): `plan.rs`×2, `sandbox.rs`×30,
  `sqlite_ro.rs`×6, `wal.rs`×7;
- `openlogi-cli` (13): `cmd/devices.rs`×8, `cmd/diag/mouse_buttons.rs`×3,
  `lib.rs`×2;
- `openlogi-core` (1): `binding/gaming.rs`.

**clippy: падает только `gearport-migrate`** (остальные 7 крейтов -
чисто). Lib - 10 ошибок:

- `too_many_lines` - `plan.rs:391` (175/100);
- `assigning_clones` - `plan.rs:428` (результат `Clone::clone()`);
- `single_match_else` - `plan.rs:448`;
- `map_unwrap_or` - `plan.rs:496`;
- `manual_let_else` - `sqlite_ro.rs:161`;
- `collapsible_if` ×5 - `sqlite_ro.rs`:123,124,146,147,165.

Lib test - ещё 6 (итого 16):

- `ptr_arg` - `plan.rs:661` (`&PathBuf` вместо `&Path`);
- `cast_possible_truncation` ×5 - `sqlite_ro.rs`:466,473,475,542
  (`usize`→`u16`), 546 (`usize`→`u32`).

### Долг существующий, не регрессия ветки

Оба красных шага воспроизводятся на `develop` в основном дереве
`D:\work\gearport` (тот же HEAD `e12cc2f6`): `fmt --check` — те же 66
диффов; `clippy -p gearport-migrate -- -D warnings` — те же ошибки.
Чинить исходники крейтов — вне зоны WP1 (зона: скрипт и отчёт).

## Как воспроизвести

```bat
cd /d D:\work\gearport-wt\w3
scripts\ci-check.cmd
echo %ERRORLEVEL%
```

## Коммит

`wave10: ci-script` — `scripts/ci-check.cmd` + этот отчёт.
