# 72h-D-w4b: WP7 — миграционный план из G HUB (read-only)

Дата: 2026-12-28. Ветка: `wave5/w4`, worktree `D:\work\gearport-wt\w4`.

## Что сделано

`tools/migrate_plan.py` — read-only построитель MigrationPlan из
реального G HUB `settings.db` (`C:\Users\Greensneak\AppData\Local\LGHUB\settings.db`),
по мотивам `tools/ghub_probe.py`:

- БД открывается строго `mode=ro` + `PRAGMA query_only`; белый список
  таблиц/колонок (`data`, `snapshots`) и ключей блоба (`devices/known`,
  `profiles`); таблицы вне белого списка фиксируются, но не читаются.
- Устройства: записи `devices/known` с маскированием секретных полей
  (`serialNumber`, `signature` — чёрный список из `probe_common`,
  `name_is_secret`); в вывод идут только тип, модель и маскированный
  отпечаток (sha256-префикс, 12 символов, дедупликация).
- Профили: `id`, `name`, `applicationId`, `activeForApplication`,
  слоты assignments.
- Маппинг на Gearport: таблица `SLOT_BUTTON_MAP` — слот G HUB ->
  кандидат `ButtonId` с явным уровнем достоверности:
  - `g6..g9` -> `ButtonId::G6..G9` (verified: 1:1 с
    `openlogi-core/src/binding/button.rs`, `G_BUTTONS`);
  - `g1..g5`, `g10`, `g11` -> UNMAPPED (в `ButtonId` нет 1:1; на G502 X
    часть — физические кнопки поверх OS-hook-поверхности);
  - `scroll1/scroll2` -> кандидат WheelTilt/Scroll (inferred);
  - `mouse_settings` -> NOT-A-BINDING (карта настройки, не кнопка).
- White-вывод: markdown по умолчанию, `--json` — полный план;
  ничего не пишется и не синхронизируется.

Запуск на этом ПК: 1 устройство (`g502x_lightspeed`, тип MOUSE),
1 профиль (DEFAULT, активен для приложения), 27 assignments
(4 G-кнопки x 2 состояния = 8 verified; 2 сперва точки; 13 UNMAPPED;
1 NOT-A-BINDING).

## Результаты прогона (кратко)

- Устройства: `g502x_lightspeed` (MOUSE, lightspeed); `serialNumber`,
  `signature` — `[СЕКРЕТ — замаскирован, str, sha256:…]`.
- Профиль `PROFILE_NAME_DEFAULT` (app `420fd454-…-146823b16147`,
  активен): 27 assignments, все карточки действий — на устройстве
  (не в БД), кроме `mouse_settings`.
- Маппинг: `ButtonId::G6..G9` — 8 строк (verified); `WheelTilt/Scroll`
  — 2 строки (inferred); UNMAPPED — `g1..g5`, `g10`, `g11` (нет 1:1).

## Чем проверено

- Невмешательство: `sha256sum settings.db` `27329b32…4166ae` и
  `settings.db-wal` `3a325819…0aebbd` до и после запуска — идентичны
  (`sha256sum -c` → OK).
- Утечка секретов: реальные `serialNumber`/`signature`/`hostId` из БД
  не встречаются ни в markdown-, ни в JSON-выводе (проверено
  подстрок в обоих артефактах — 0 совпадений).
- Краевые случаи на синтетике (удаляются): пустая БД, BLOB не-JSON,
  отсутствующий файл, БД с лишними таблицами (`evil_table`,
  `private_data`) — везде rc=0, отметка в отчёте, без трейсбеков;
  `--json` — валидный JSON (27 assignments).
- Код Python, сборка/тесты Rust не затрагивались, `cargo-msvc.cmd` не
  требовался.

## Коммит

`wave5: wp7-migrate-plan` — `tools/migrate_plan.py`,
`docs/reports/72h-D-w4b.md`.