# Ревью волны 22 — 2026-12-28

Зона: `9b69985a..2c41568d` (9 коммитов + мердж флеш `528f636c`/`f7e08293`),
ветка `wave23/w5`, worktree `D:\work\gearport-wt\w5`. Код не менялся;
только этот отчёт.

## Состав волны

| Коммит | Тема | Тип изменений |
|---|---|---|
| `bbedf57b` | cli-fmt-clippy | `gearport-migrate`: извлечение `device_plans`/`profile_plans`, let-chains, rustfmt; `receiver.rs` — формат |
| `2ceb6043` | e2e-real-lgs | `scripts/e2e-migrate.cmd`: удалён демо-план-фолбэк, падение вслух |
| `6f91fdf4` | diag-legacy-live | `gearport-cli`: только тесты в `diag/legacy.rs` |
| `46507ef6` | legacy-corrupt-fuzz | `gearport-legacy/tests/decode_corrupt.rs` — фазз-тесты |
| `802fcc30` | tools-tests | `tools/tests/test_vendor_autostart_audit.py` |
| `3d8ebb0d`, `fbdb2d13`, `0e89549a` | отчёты | только `docs/` |
| `f7e08293` (флеш, `528f636c`) | gui-stack-overflow | `gearport-desktop/build.rs`: `/STACK:8388608`; `smoke-launch.py` |

## Итог: 0 critical, 0 high

Все изменения кода в волне — форматирующие/рефакторинговые или тестовые,
кроме флеш-фикса стека, который проверен ниже.

## Ключевые проверки

### 1. `bbedf57b` — эквивалентность рефакторинга `plan.rs`

Сравнены старая (`9b69985a`) и новая версия функции поштучно:

- ветка `parsed == None` присутствует в обеих версиях:
  `UNPARSED`/`unparsed` + пуш в `unmapped` (старый `plan.unmapped_assignments`,
  новый локальный `unmapped`, затем `plan.unmapped_assignments = unmapped`);
- порядок и условия `SLOT_BUTTON_MAP` / `mouse+settings` / `UNPARSED` идентичны;
- `map_or_default(b.suggest_button(&card))` эквивалентен `...map(...).unwrap_or_default()`;
- `convert.rs`: `bindings.get(&button.to_string())` → `bindings.get(&button)` — тот же lookup.

`receiver.rs` — только переупорядочивание импортов и rustfmt.

### 2. Флеш `f7e08293` — фикс переполнения стека

- `build.rs`: `cargo:rustc-link-arg=/STACK:8388608` (MSVC) и
  `-Wl,--stack,8388608` (gcc) — 8 МиБ.
- Независимая проверка стендом (отдельный крейт с тем же `build.rs`,
  `cargo-msvc.cmd` + `dumpbin /headers`): `SizeOfStackReserve = 0x800000`.
- Реальный артефакт `target/debug/gearport-desktop.exe`:
  `dumpbin /headers` → `size of stack reserve = 0x800000`, `machine (x64)`.
- `python crates/gearport-desktop/scripts/smoke-launch.py`:
  `PASS: process stayed alive for 5s`, exit 0.

### 3. Тесты (только `cargo-msvc.cmd`, дерево чистое)

| Прогон | Результат |
|---|---|
| `test -p gearport-migrate` | 103/103 |
| `test -p gearport-legacy` | 68 + 5 (фазз) + 3 (реплей) = 76/76 |
| `test -p gearport-cli` | 318/318 |

Фазз-тесты (`decode_corrupt.rs`): детерминированный PRNG, 4 класса
коррупции, проверяется отсутствие паники и стабильность разбора —
корректно устроен, без `#[ignore]`.

### 4. Прочее

- `e2e-migrate.cmd`: удаление демо-фолбэка — улучшение честности
  конвейера (падает вслух вместо подмены), без изменения продакшн-кода.
- Секреты: звонок по `scripts/`, `tools/` не показал учёток/ключей
  (только маскированные поля).
- Предупреждения манифеста (`workspace.package.description`,
  неиспользуемый `gearport-permissions` в `gearport-desktop`) —
  существовали до волны, не регрессия.

## Замечания (информационно, не блокируют)

1. Флеш-фикс повышает лимит стека; корневой источник (глубокая
   рекурсия инициализатора i18n) остаётся — при росте каталога
   8 МиБ может снова стать тесно. `smoke-launch.py` — страж регрессии.
2. `build.rs` дублирует args для MSVC и gcc; на Windows это SAFE,
   но на linux-сборках двух веток нет — не баг, не критично.

## Вердикт

Волна 22 — чистая: 0 critical, 0 high. Флеш-фикс стека проверен на
реальном артефакте. Коммит: `wave23: review-wave22`.