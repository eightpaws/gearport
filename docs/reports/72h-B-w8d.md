# Отчёт WP0.1: код-карта v4 (72h-B-w8d)

Дата: 28.12.2026. Ветка: `wave13/w8`, worktree `D:\work\gearport-wt\w8`,
HEAD `da0ba1fd` (merge wave12: wave12/w8).
Код не менялся; изменены `docs/GEARPORT-CODE-MAP.md` (v3 -> v4) и этот
отчёт.

## Что сделано

`docs/GEARPORT-CODE-MAP.md` обновлён по фактическому состоянию дерева
после волн 9-12 (хвост `da0ba1fd`):

1. **Раздел 1.2 «Что нового после v3»**: все задачные коммиты волн
   9-12 - по ветке на каждый крейт/файл (см. карту):
   - волна 9: `qa-g710-replay` (2 интеграционных теста реплея G710+),
     живые прогоны (72h-D-w1, 72h-F-live), `receiver-slots`-спека;
   - волна 10: `gearport migrate apply` (песочница, коды 0/2/4/5/6),
     `g710-write-plan`, `devinfo-extension`, `devices` + `battery`,
     `scripts/ci-check.cmd`;
   - волна 11: бинарь `gearport` в `gearport-cli` (`[[bin]]`),
     `usbpcap_g710_parse.py` (474 строки, 34 теста), спеки
     `camera-audio-info`/`legacy-devices`/`g502x-gshift-dpi`,
     `demo-dry-run.cmd`;
   - волна 12: `g710-dryrun-writer` (`gearport-legacy/src/writer.rs`,
     676 строк, `WritePlan`/`SimulatedDevice`, живого канала нет),
     `migrate-convert` (`gearport-migrate/src/convert.rs`, 358 строк,
     `convert` -> Gearport TOML, `schema_version = 11`, только
     verified-биндинги; в бинари не подключён), `devices-receiver-slots`
     (`ReceiverSlots.capacity/slots`, `pairing_slots()`),
     `gshift-dpi-impl` (`default_dpi_index`/`default_dpi()`, G502 X -
     1600), `desktop-brand-wire` (10 литералов -> `brand::APP_NAME`).
2. **Таблица крейтов**: обновлены Rust-строки (404 242) и тест-атрибуты
   (5 588) по фактическому `git ls-files` + `grep`; прогоны - см. ниже.
3. **Раздел 8 «Текущие числа тестов»** (новый): прогон каждого крейта
   через `D:\work\gearport\cargo-msvc.cmd` 28.12.2026 в этом worktree.
4. **WP-статусы (5.1)**: WP0/WP0.1 - частично (поля: `APP_NAME` в
   desktop, бинарь `gearport`); WP1 - QA + реплей-тест; WP2 - слоты +
   `battery`; WP4 - + `default_dpi()`; WP5 - + dry-run writer (57);
   WP7 - + `convert` (80) + `apply` (262).
5. **Раздел 7 «Статусы волн»**: добавлены хеши волн 9-13.

## Проверка (только `D:\work\gearport\cargo-msvc.cmd`, worktree `w8`, 28.12.2026)

| Команда | Результат |
|---|---|
| `test -p gearport-legacy` | 57/57 (54 либ + 3 реплей) |
| `test -p gearport-migrate` | 80/80 |
| `test -p gearport-qa` | 37/37 (35 либ + 2 `g710_replay`) |
| `test -p gearport-core` | 529/529 |
| `test -p gearport-cli` | 262/262 |
| `test -p gearport-device` | 873/873 |
| `test -p gearport-device-registry` | 30/30 |
| `test -p gearport-desktop` | 945/946; 1 падение - `app::tests::corpus::contributed_corpus_projects_identity_...` (утверждает «все устройства оффлайн»); файл теста не менялся с апстрима `fe60c43f`, падение воспроизводится на чистом `HEAD`, зафиксировано в `72h-B-w8c`; **не волновое, чинится отдельно** |
| `python -m unittest discover -s tools/tests` | 100/100 (27+17+22+34) |
| `find crates xtask -name '*.rs' \| xargs cat \| wc -l` | 404 242 |
| тест-атрибуты (`#[test]`/`#[tokio::test]`/`#[gpui::test]` по `*.rs`) | 5 588 |

## Итог

- Карта v4 покрывает волны 9-12: новые функции
  (`writer.rs`, `convert.rs`, `default_dpi()`, receiver-слоты,
  `migrate apply`, бинарь `gearport`, `usbpcap_g710_parse.py`,
  `ci-check.cmd`, `demo-dry-run.cmd`), тесты (5 588 атрибутов;
  прогоны - раздел 8 карты), WP-статусы, спеки (18 файлов), крейты
  (24 + xtask), `tools/` (7 модулей + 4 тест-файла).
- Ограничения соблюдены: код не менялся, ветка не менялась, не
  пушилось, в `develop` не мержилось, секреты не выводились.
- Коммит: `wave13: code-map-v4`.