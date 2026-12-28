# Ревью волны 7 (до d9094b76 включительно)

Дата: 28.12.2026. Ревьюер: сессия _verifier_1, ветка `wave8/w5`,
ворктри `D:\work\gearport-wt\w5`. Код не менялся; только чтение
и локальные прогоны тестов через `D:\work\gearport\cargo-msvc.cmd`.

Вердикт: **принято условно**. Критических и блокирующих находок
нет, утечек секретов нет; два medium и два замечания (см. ниже).

## Состав волны

| Коммит | Тема | Файлы |
|---|---|---|
| `2d4a4885` | `wave7: wp2-devinfo-fix` | `openlogi-cli/src/cmd/devices.rs` +133/-1, `72h-C-w9.md` |
| `7ef86342` | `wave7: wp1-diff-report` | `gearport-qa/src/differential.rs` +142, `72h-C-w10.md` |
| `71a2a3b0` | `wave7: tools-audit` | `tools-audit.md`, `migrate-contract.md` |
| `a77991e5` | `wave7: vendor-modularity` | `vendor-modularity.md`, `72h-C-w8c.md` |
| `79d26be8` | `wave7: wp7-lgs-plan` | `tools/migrate_plan.py` +493, тесты, `72h-D-w4d.md` |
| `e950d7d7` | `wave7: wp4-diag-buttons` | `diag/mouse_buttons.rs`, `lib.rs`, `72h-C-w7-1.md` |
| `8b8157c9` | `wave7: g502x-live-checklist` | `g502x-live-checklist.md`, `fixtures/notes/` |

## Утечки секретов

Искано по диффу всех семи коммитов (паттерны `password`, `token`,
`api_key`, `secret`, `BEGIN (RSA|EC|OPENSSH)`, `AKIA`, `ghp_`,
`sk-`, `Bearer`). Единственные совпадения, описания маскировки:
подстрочное правило в `tools-audit.md` и проверка в `72h-D-w4d.md`
("token, secret в JSON-плане: 0 совпадений"). Значений секретов
в код и доки не попало.

Второстепенное: `tools/migrate_plan.py` содержит захардкоженный
путь `C:\Users\Greensneak\...` в дефолте `--db`. Это личный
путь, не секрет; значение переопределяется флагом.

## Находки

### M1. `--slots` не проходит `cargo fmt --check`

Строки, введённые `e950d7d7` (`mouse_buttons.rs:172,182`,
`lib.rs:336,355`) и `2d4a4885` (`devices.rs:808`), не соответствуют
rustfmt. Итог: `cargo fmt -p openlogi-cli -p gearport-qa -- --check`
даёт 12 диффов. Отчёты `72h-C-w7-1.md` и `72h-C-w10.md`
декларируют "fmt --check чист", на текущем тулчейне это
не воспроизводимо; часть диффов (`devices.rs:206,278,342,516`)
введена в волнах 3/4, то есть дрейф тулчейла поверх старых
дефектов, но строки волны 7 сами сломали формат. Перед пушем
волны 8 нужен `cargo fmt -p openlogi-cli`.

### M2. Мёртвый код и неточный docstring в `tools/migrate_plan.py` (79d26be8)

В `_lgs_build` переменные `errors`/`notes` объявлены дважды:
первый набор (~строка 266) перезаписан идентичным вторым
(~строка 306). Значения совпадают, корректность плана не
страдает (тесты зелёные), но это мёртвый код. `install_dir`
в `_lgs_build` не используется. Docstring `lgs_parse_xml`
обещает вайтлист `gameApplets[*].launch.params`, а код
вайтлистит только `launch.type`. Почистить в волне 8.

### Z1. Падение `clippy --all-targets` через `gearport-migrate` (долг волны 6)

`cargo clippy -p openlogi-cli --all-targets -- -D warnings`
краснеет не на коде `openlogi-cli`: `gearport-migrate`
(волна 6, вошёл через `d9094b76`) не проходит `-D warnings`
на rust 1.101 (`too_many_lines`, `collapsible_if`,
`assigning_clones`, `single_match_else`, `map_unwrap_or`,
`manual_let_else`, 10 ошибок). `clippy -p openlogi-cli --no-deps`
чист, `clippy -p gearport-qa --all-targets -D warnings` чист.
Логика `openlogi-cli`/`gearport-qa` не затронута, но гейт
пуши волны 8 его поднимет, чинить в волне 8.

### Z2. Неточности в отчётах волны (не код)

- `72h-C-w7-1.md` заявляет "clippy --all-targets -D warnings = 0
  для openlogi-cli", на текущем тулчейне не воспроизводимо
  (причина в зависимостях, см. Z1).
- `72h-C-w9.md`: 236 тестов `openlogi-cli`, на текущем тулчейне
  234 (2 теста не воспроизводятся без живого устройства;
  234 подтверждены прогоном).

## Что проверено

- `cargo-msvc.cmd test -p gearport-qa`: 30/30 зелёные
  (`diff_fixtures`, `render_markdown` из 7ef86342).
- `cargo-msvc.cmd test -p openlogi-cli`: 234/234 зелёные
  (`--slots` из e950d7d7, `device_rows` из 2d4a4885).
- `python tools/tests/test_migrate_plan.py`: 17/17 зелёные.
- `cargo-msvc.cmd clippy -p gearport-qa --all-targets -- -D warnings`: 0;
  `clippy -p openlogi-cli --no-deps`: 0.
- `cargo-msvc.cmd fmt -p openlogi-cli -p gearport-qa -- --check`:
  12 диффов (M1).
- Символьная проверка ссылок: `G502_X_LIGHTSPEED`,
  `GamingLayout::slots`, `Button::label` существуют; фикстуры
  `g502-x-lightspeed-001`, `g512-001`, `g915-plus-tkl-0001`
  на месте; `LOGITECH_VENDOR_ID` сверен в
  `crates/gearport-legacy/src/lib.rs:45`.
- Секрет-скан диффа всех семи коммитов: чисто.
- Документация (`migrate-contract.md`, `vendor-modularity.md`,
  `g502x-live-checklist.md`, `tools-audit.md`) прочитана,
  противоречий с кодом нет.

## Итог

Волна 7 принята условно: критических и блокирующих находок
нет, утечек нет. Для волны 8 обязательны: `cargo fmt`
для `openlogi-cli` (M1), чистка `migrate_plan.py` (M2),
починка `clippy` для `gearport-migrate` (Z1) как долг
волны 6.