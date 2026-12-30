# 72h-D · WP7: LGS 9.04 - живой прогон `migrate plan --source lgs`

Дата: 2026-12-28 · Ветка: `wave17/w4` (worktree `D:\work\gearport-wt\w4`)

## Что сделано

Прогон команды `gearport migrate plan --json --source lgs` на реальном
LGS 9.04 (реестр HKLM `9.04.49`, `%LOCALAPPDATA%\Logitech\Logitech Gaming
Software` с `settings.json` + `profiles\{09D92D75-...}.xml`, G710/G600),
сверка с Python-эталоном `tools/migrate_plan.py::lgs_plan` и контракт
`docs/specs/migrate-contract.md` §3/§4.2. Найдены и исправлены два
реальных баг-формата в Rust-двойнике `crates/gearport-migrate`:

1. **Дубли/multi-учёт `shift_states`** (`src/lgs_plan.rs`,
   `parse_profile_xml`): один `contextid` в LGS-профиле встречается в
   нескольких `<assignments>`-блоках (на реальном G710-профиле `G1`
   - в 6 блоках, 9 строк `shiftstate`). Парсер копил каждое вхождение
   в `Vec`, поэтому план выдавал `shift_states: [1, 1, 2, 3, 1, 2, 3, 1]`
   вместо покрытых режимов `[1, 2, 3]` (эталон: `sorted(set(...))`).
   Правка: после разбора - `sort_unstable() + dedup()` на группу
   `contextid`; срез 1/2/3 и `note` про shiftstate вне контракта -
   как прежде.
2. **Абсолютный хостовый путь в `source_ref.path`** (`build_profile_items`):
   было `./C:\Users\Greensneak\AppData\Local\...\{GUID}.xml:...` -
   план не детерминирован между машинами и содержит реальный путь
   пользователя. Стало `./{GUID}.xml:...` (имя артефакта), как в
   Python-эталоне и контракте («XPath внутри артефакта»).
3. Новые тесты (`src/lgs_plan.rs::tests`):
   `repeated_contextid_across_assignments_blocks_is_deduped_and_sorted`
   (два `<assignments>`-блока с одним `contextid`, включая
   `shiftstate=4` - парсер хранит все уникальные значения, план
   срезает 1/2/3 и пишет `note`), `source_ref_paths_stay_inside_the_artifact`
   (пути `source_ref` - относительные, без хостовых префиксов).

Не тронуто (осознанно): `source.version` - Rust берёт версию из
HKLM `SOFTWARE\Logitech\Logitech Gaming Software` (`9.04.49`), Python
склеивает DisplayName+DisplayVersion из `Uninstall`-ключей
(`Logitech Gaming Software 9.04 9.04.49`); оба состояния валидны по
§3 (просто строка), поведение задокументировано в коде
`lgs/windows.rs`. Теги `lgs-gameapplet-*` (sha256-префикс в Rust
против sha1 в Python) и кавычки в `macro['name']` - стилистические
расхождения двойников, не баги. Дубли целевых путей в плане
(`dpi/.../reportrate` ×3, `profile.json#game-applets` ×6) - одинаковы
в Rust и Python-эталоне (одна цель - несколько источников-режимов);
`apply`-песочница их отклоняет, но это поведение за рамками
WP7-проверки плана.

## Чем проверено

- `cargo test -p gearport-migrate` - 102/102 OK (включая два новых
  теста); `cargo test -p gearport-cli migrate` - 45/45 OK.
- `cargo clippy -p gearport-migrate --all-targets -- -D warnings` -
  19 ошибок, все предсуществующие (сравнение с базой `git stash`:
  тот же набор в `plan.rs`, `sqlite_ro.rs`, `convert.rs`,
  `Cargo.toml`); новых от правок - 0.
- Живой прогон (Windows, `cargo-msvc.cmd`):
  `gearport migrate plan --json --source lgs` - exit 0, 122 пункта,
  `source.version = 9.04.49`, `lgs-binding-G1.shift_states = [1, 2, 3]`,
  `source_ref` вида `./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:...`;
  JSON валиден, дедупликация `ids`/`shift_states` - без дублей,
  `sha256` - 64 hex-символа.
- Дифф с Python-эталоном `tools/migrate_plan.py --lgs --json` на том
  же реальном каталоге: после нормализации (теги gameapplet, кавычки
  имён, формат версии) набор пунктов и все поля идентичны.

## Отчёт

`docs/reports/72h-D-w4j.md` (этот файл). Коммит:
`wave17: migrate-lgs-live` (ветка `wave17/w4`, без пуша).