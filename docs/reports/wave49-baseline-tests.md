# Волна 49: базовые тесты, ветка `wave49/w8`, HEAD `aa7c19c1`

Дата: 29.12.2026. Worktree: `D:\work\gearport-wt\w8`, ветка `wave49/w8`,
HEAD `aa7c19c1` (`chore: bump version to 0.1.0 for auto-update live test`),
дерево чистое на момент прогона. Инструментарий:
`D:\work\gearport-wt\w8\cargo-msvc.cmd` (MSVC,
`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`). Код не менялся;
отчёт только фиксирует фактическое состояние до волны 49. Команды запущены
по одной, в той же последовательности.

## Сводка

| # | Область | Команда | RC | Результат |
|---|---|---|---|---|
| 1 | gearport-migrate | `test -p gearport-migrate` | 0 | PASS: 132 + 5 = 137 passed, 0 failed |
| 2 | gearport-guard | `test -p gearport-guard` | 0 | PASS: 19 passed, 0 failed |
| 3 | gearport-cli, guard | `test -p gearport-cli guard` | 0 | PASS: 17 passed, 0 failed, 439 filtered out |
| 4 | gearport-cli, advice | `test -p gearport-cli advice` | 0 | PASS: 21 passed, 0 failed, 435 filtered out |
| 5 | gearport-desktop, `state::inventory` | `test -p gearport-desktop state::inventory` | 0 | 0 passed, 0 failed, 1025 filtered out: фильтр не совпал ни с одним тестом (см. ниже) |

Падений нет ни в одном наборе.

## 1. `cargo-msvc.cmd test -p gearport-migrate` — PASS (RC 0)

- Либ-таргет: 132 теста, все `ok`, 0.1.08 с.
- Интеграционный таргет `tests\options_plus_fixture.rs`: 5 тестов, все `ok`,
  0.02 с.
- Бинарный таргет и doc-тесты: 0 тестов.
- Сборка: 5.05 с (инкрементальная).

## 2. `cargo-msvc.cmd test -p gearport-guard` — PASS (RC 0)

- Либ-таргет: 19 тестов, все `ok`, 0.01 с (модули `apply`, `policy`,
  `windows`).
- Doc-тесты: 0.

## 3. `cargo-msvc.cmd test -p gearport-cli guard` — PASS (RC 0)

- Фильтр `guard` внутри `gearport-cli`: 17 тестов в `cmd::guard::tests`,
  все `ok`, 0.03 с, 439 отфильтровано.
- Бинарный таргет: 0 тестов.
- Сборка после перекомпиляции зависимостей: 30.1.06 с.

## 4. `cargo-msvc.cmd test -p gearport-cli advice` — PASS (RC 0)

- Фильтр `advice` внутри `gearport-cli`: 21 тест в `cmd::advice::tests`,
  все `ok`, 0.01 с, 435 отфильтровано.
- Бинарный таргет: 0 тестов.

## 5. `cargo-msvc.cmd test -p gearport-desktop state::inventory` — 0 тестов

Формальный результат команды: RC 0, `0 passed; 0 failed; 1025 filtered out`
(только таргет `src\main.rs`, у крейта нет либ-таргета; сборка 1 мин 09 с).

Факт состояния: модуль `src\state\inventory.rs` тестов не содержит
(ни одного `#[test]`), поэтому фильтр `state::inventory` не матчится ни с
одним именем теста. Тесты, покрывающие инвентарь, живут в других модулях:
`state::tests::*` (например `state::tests::device_list::*`) и
`state::devices::tests::*`.

Диагностический прогон (не входит в задание, чтобы описать фактическое
покрытие): `test -p gearport-desktop inventory` — 2 теста, оба `ok`:

- `state::devices::tests::zero_unit_direct_inventory_is_transient`
- `state::tests::device_list::an_empty_receiver_appearing_is_an_inventory_change`

## Вывод

До волны 49 все пять заданных наборов зелёные: 137 + 19 + 17 + 21 = 194
теста прошли, 0 упало. Пятая команда не нашла ни одного теста по фильтру —
это зафиксировано выше и не является падением.