# 72h-D-w4d: WP7 - LGS 9.04 в migrate_plan (реестр/файлы по белому списку)

Дата: 2026-12-28. Ветка: `wave6/w4`, worktree `D:\work\gearport-wt\w4`.

## Что сделано

1. `tools/migrate_plan.py` - добавлен разбор LGS 9.04 (ранее - только
   G HUB `settings.db`):
   - `lgs_parse_xml()`: `profiles\{GUID}.xml` по белому списку
     контракта `docs/specs/migrate-contract.md` §4.2: макросы
     (имя, guid, тип keystroke/mousefunction/multikey, repeatmode),
     привязки (contextid, shiftstate, macroguid; группировка по
     контексту), pointers (reportrate, dpitable, movement),
     backlight (цвет по режимам), script (только длина как данные,
     не выполнять);
   - `settings.json`: только белый список §4.2 -
     `current_profile_id`, `profiler.defaultProfile`,
     `profiler.lastProfile`, `mainapp.autostart`,
     `mainwindow.lastUsedDevice`, `gameApplets[*].launch.type`;
     `mobile.service_guid`, `analytics`, прочее не читается;
   - реестр: версия LGS из HKLM (маркер detect) через
     `lgs_probe.lgs_version_from_hklm()`; HKCU Log\* вне белого
     списка - не читается;
   - `lgs_plan()`/`_lgs_build()` выводят `MigrationPlan` в форме
     контракта §3 (schema_version=1, kind, built_at, source.id=
     'lgs', items[], backup[], crosschecks[]); диагностика
     (ошибки/примечания) вынесена из плана (inline
     `additionalProperties: false` §3);
   - `shift_states` ограничены контрактом (enum 1/2/3);
     shiftstate=4 в профиле - вне контракта, помечен в notes;
   - CLI: `python tools/migrate_plan.py --lgs [--lgs-dir DIR]
     [--json]`; путь G HUB (`--db`) не изменился.

2. `tools/tests/test_migrate_plan.py` - 17 тестов (stdlib unittest,
   временные каталоги): разбор макросов по типам, группировка
   привязок по contextid, pointers/backlight, длина скрипта,
   невалидный XML; валидность плана через
   `sandbox_apply.validate_plan` (0 ошибок), отсутствие
   секретов/`service_guid`/небелых ключей в выводе, детерминизм,
   уникальность id, ошибка при отсутствии каталога, невмешательство
   (sha256 файлов до/после), CLI end-to-end (markdown + JSON,
   JSON проходит валидацию); обратная совместимость G HUB-ветки.

## Результаты прогона на этом ПК (read-only)

- LGS 9.04.49 найден (HKLM + `%LOCALAPPDATA%\Logitech\Logitech
  Gaming Software`); профиль `{09D92D75-...}.xml` ("Профиль по
  умолчанию"), 1 устройство G600 + G710.
- План: 122 элемента - 65 gearport-macro, 38 gearport-binding,
  10 gearport-profile, 6 gearport-dpi, 2 gearport-backlight,
  1 gearport-autostart; `validate_plan` - 0 ошибок.
- Примечания: shiftstate=4 у G1..G12 - вне контракта (записаны
  только 1/2/3); скрипт 91 байт - только длина, не выполнять.
- Невмешательство: sha256 `settings.json`, `profiles\*.xml`,
  `Applets\*\logi.cfg` до и после запуска - идентичны (3 файла,
  0 изменений).
- G HUB-прогон не сломан: план из `settings.db` строится как
  раньше (1 устройство, 1 профиль, 27 assignments).

## Чем проверено

- `python tools/tests/test_migrate_plan.py` - 17/17 OK.
- `python tools/tests/test_sandbox_apply.py` - 22/22 OK (регрессия
  песочницы не задета).
- Валидация плана через `sandbox_apply.validate_plan` - 0 ошибок.
- Секреты: подстрок `serialNumber`, `hostId`, `service_guid`,
  `token`, `secret` в JSON-плане - 0 совпадений; `analytics` не
  входит в белый список settings.json (покрыто тестом).
- Изменений Rust нет, `cargo-msvc.cmd` не требовался (Python-
  инструмент; проверка - тесты и прогон выше).

## Коммит

`wave7: wp7-lgs-plan` - `tools/migrate_plan.py`,
`tools/tests/test_migrate_plan.py`, `docs/reports/72h-D-w4d.md`.