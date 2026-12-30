# 72h-D-w4g: WP7 - Rust `plan_lgs()`: LGS 9.04 -> MigrationPlan в gearport-migrate

Дата: 28.12.2026. Ветка: `wave14/w4`, worktree `D:\work\gearport-wt\w4`.

## Что сделано

1. `crates/gearport-migrate/src/lgs_plan.rs` (новый модуль, ~1200 строк с
   тестами) - Rust-двойник `tools/migrate_plan.py::lgs_plan` (контракт
   `docs/specs/migrate-contract.md` §3, §4.2):
   - `plan_lgs(lgs_dir) -> LgsPlanOutput`: read-only; версия LGS и маркеры
     берутся из `lgs::detect()` (HKCU/HKLM, только белый список не-секретных
     значений); внутренний `build()` принимает detection-вход для герметичных
     тестов без реестра;
   - `settings.json` - только белый список §4.2: `current_profile_id`,
     `profiler.defaultProfile`, `profiler.lastProfile`, `mainapp.autostart`,
     `mainwindow.lastUsedDevice`, `gameApplets[*].launch.type`;
     `mobile.service_guid`, `analytics`, прочее не читается;
   - `profiles\*.xml` (quick-xml 0.1.01, только локальные имена тегов, как
     `_local()` в Python-двойнике): макросы (`name`, `guid`, `repeatmode`,
     тип keystroke/mousefunction/multikey), привязки (группировка по
     `contextid`, `shiftstate`, `macroguid`), pointers (`reportrate`,
     `dpitable` x/y/enabled, `movement`), backlight, script (только длина
     как данные, не выполнять);
   - форма плана - ровно схема §3: `schema_version=1`,
     `kind="gearport-migration-plan"`, `built_at` (UTC, `timestamp`),
     `source.id="lgs"`, `items[]`, `backup=[]`, `crosschecks[]`
     (no-assignment-duplicates, autostart-matches); диагностика (errors,
     notes) вынесена из плана (`additionalProperties: false` §3) в
     `LgsPlanOutput::diagnostics`;
   - `shift_states` ограничены контрактом (1/2/3); значения вне списка
     (например 4) помечаются в notes, в план не попадают;
   - `items[].sha256` - хэш исходного артефакта (settings.json / *.xml)
     как стартовое состояние; `plan.to_json()` проходит
     `sandbox::validate_plan` (0 ошибок);
   - детерминизм: файлы сортируются, assignments - BTreeMap по contextid,
     gameApplets - сортировка ключей, id gameapplet - sha256-префикс8 ключа;
   - ни один секрет не попадает в план: тест проверяет отсутствие
     `service_guid`/`serialNumber`/`hostId`/значений в JSON.

2. `crates/gearport-migrate/src/lib.rs`: подключён `pub mod lgs_plan;`.
3. `crates/gearport-migrate/Cargo.toml`: добавлена зависимость
   `quick-xml = "0.1.01"` (уже в `Cargo.lock` через другие краеты;
   `Cargo.lock` обновлён - связь `gearport-migrate -> quick-xml`).

Зона: `crates/gearport-migrate/**` (+ неизбежный `Cargo.lock`).
План/детект/бэкап/песочница/конвертация не тронуты; Python-инструменты
(`tools/`) не менялись.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-migrate` -
  88/88 тестов зелёные, из них 8 новых в `lgs_plan::tests`: полный план
  валиден по `sandbox::validate_plan` (0 ошибок), состав items
  (4 настройки + autostart + gameapplet + 2 макроса + 2 привязки +
  reportrate + dpi + backlight), 64-символьные hex-sha, фильтры
  shiftstate=4 с заметкой, длина скрипта как данные, отсутствие секретов,
  отсутствующий каталог (валидный пустой план + ошибка), битый XML
  (ошибка, не паника), парсер держит белый список значений, реестр
  читается read-only.
- `D:\work\gearport\cargo-msvc.cmd clippy -p gearport-migrate --all-targets
  -- -D warnings` - 0 ошибок в `lgs_plan.rs`; оставшиеся 16 ошибок
  (`plan.rs`, `sqlite_ro.rs`) - предсуществующие, проверено на чистом
  дереве до правок (та же выборка файлов).
- Реальный прогон на этом ПК (read-only, `%LOCALAPPDATA%\Logitech\
  Logitech Gaming Software`, LGS 9.04.49): 122 элемента - 65
  gearport-macro, 38 gearport-binding, 10 gearport-profile, 6
  gearport-dpi, 2 gearport-backlight, 1 gearport-autostart;
  `validate_plan` - 0 ошибок; скрипт 93 байт - только длина. Прогон
  выполнен временным интеграционным тестом (удалён после проверки:
  зависел бы от состояния хоста).
- Невмешательство: builder не открывает файлы на запись; `plan_lgs`
  читает только `settings.json` и `profiles\*.xml`.

## Коммит

`wave14: migrate-lgs-plan` - `crates/gearport-migrate/src/lgs_plan.rs`,
`crates/gearport-migrate/src/lib.rs`, `crates/gearport-migrate/Cargo.toml`,
`Cargo.lock`, `docs/reports/72h-D-w4g.md`.