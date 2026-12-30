# Wave17 review — критерии, находки, проверка

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w5`, ветка `wave18/w5`.
Диапазон ревью: `23a72286..7a859b05` (wave17). Код не менялся; отчёт —
единственный артефакт. Сборка/тесты только через `D:\work\gearport\cargo-msvc.cmd`.

## Состав волны (7 коммитов)

| Коммит | Тема | Файлы |
|---|---|---|
| `0f428e71` | autostart-plan | `tools/vendor_autostart_audit.py`, `tools/tests/test_vendor_autostart_audit.py` (+466/−6) |
| `e360df23` | privacy-readonly-review | `docs/reports/privacy-readonly-review.md` (+138) |
| `df6450b8` | acceptance-map | `docs/reports/acceptance.md` (+115) |
| `e3f3005e` | code-map-v6 | `docs/GEARPORT-CODE-MAP.md`, `docs/reports/72h-B-w8f.md` (+259/−52) |
| `cc5a9e54` | devices-camera-live | `crates/gearport-cli/src/cmd/devices.rs` (+27/−4) |
| `c4b7bc69` | migrate-lgs-live | `crates/gearport-migrate/src/lgs_plan.rs` (+101/−3) |
| `42790e12` | cli-receiver-slots | `crates/gearport-cli/src/cmd/receiver.rs` (+351), `cmd.rs` (+5) |

## Находки

### HIGH-1. `cargo fmt --all -- --check` — красный гейт, 93 блока в 19 файлах

Проверено локально (`cargo-msvc.cmd fmt --all -- --check`, EXIT 1). Из 93
блоков 23 приходятся на НОВЫЕ файлы волны 17:

- `crates/gearport-migrate/src/lgs_plan.rs` — 17 блоков;
- `crates/gearport-cli/src/cmd/receiver.rs` — 6 блоков.

Остальные 70 — предсуществующие (`sandbox.rs` 30, `wal.rs` 7,
`fixture_manifests.rs` 7, `sqlite_ro.rs` 6 и др.). Но CI-джоба `rustfmt`
(`.github/workflows/ci.yml:101`) на рабочем дереве падает независимо от
происхождения блоков: волна 17 добавила 23 новых нарушения и не закрыла ни
одного старого. По смыслу это не «косметика»: проект сам требует зелёный
`fmt` как условие приёмки (критерий 7 в `acceptance.md` сам это фиксирует).

### HIGH-2. `cargo clippy -p gearport-migrate -p gearport-cli --all-targets -- -D warnings` — красный гейт (28 ошибок)

Проверено локально, EXIT 101. Раскладка по файлам:

- `gearport-migrate/src/sqlite_ro.rs` — 11 (lib) / 6 (в тестах);
- `gearport-migrate/src/plan.rs` — 5 / 4;
- `gearport-migrate/src/convert.rs` — 1 / 1.

Это файлы волн 15-16, не 17 — сами файлы 17 (`lgs_plan.rs`, `receiver.rs`,
`devices.rs`) в список ошибок не попадают. Тем не менее CI-джоба
`clippy --workspace --all-targets -- -D warnings` (`ci.yml:191`) красная,
и `acceptance.md` (критерий 7) сам это признаёт. Формально — долг волны,
технически он не закрыт; для приёмки wave17 это блокер гейта, не
дефект кода волны.

### MEDIUM-1. `receiver slots` прерывает всю команду на первой ошибке открытия канала

`discover_receivers` (`crates/gearport-cli/src/cmd/receiver.rs`):
`backend.open_hidpp(&node).await?` — ошибка открытия одного узла
пропагируется наверх и убивает весь обзор. Для read-инвентаря мягче было бы
пропустить узел с пометкой в `eprintln` (как сделано для `list_receiver_slots`
и для гарда под lock). Не критично (команда read-only, ошибка видна),
но это несогласованность обработки ошибок в одной функции.

### MEDIUM-2. Документационная ссылка в `receiver.rs`

Модуль документирует `gearport_device::list_receiver_slots`, а фактический
импорт идёт из `gearport_hid::*` (реэкспорт). Путь `gearport_hid::
list_receiver_slots` тоже валиден, но документационная ссылка ведёт не туда,
куда реально подключается код. Косметика.

### OK — что проверено и не нашло проблем

- `receiver slots`: мьютекс `lock_receiver_registers(&node.id, ...)`
  держится через RAII-гард до конца итерации; `Channel` закрывается через
  `Drop`; ошибок не глотает; `find_receiver` — чистый реестр. Тесты
  `cmd::receiver::tests::*` — 6/6 зелёные, весь `gearport-cli` — зелёный
  (289 тестов, 0 падений).
- `lgs_plan`: `source_ref.path` теперь относительный (`./<имя файла>`);
  тест `source_ref_paths_stay_inside_the_artifact` проходит.
- `devices.rs`: `project_private_fields` корректен — при `Redact`
  никогда не затирает `null` в `REDACTED`; полевые тесты обновлены.
- `tools/vendor_autostart_audit.py`: **read-only подтверждён** — единственный
  `subprocess` это `schtasks /query` (чтение); `--plan` печатает команды как
  текст и не исполняет; `reg`/`sc` доступны только как строки в выводе.
  Секретов/PII в выводе нет (HWID, имена служб, пути задач — открытые
  системные данные). Тесты `tools/tests/test_vendor_autostart_audit.py` —
  33/33.
- Документальные коммиты (`acceptance.md`, `privacy-readonly-review.md`,
  `GEARPORT-CODE-MAP.md`, `72h-B-w8f.md`) — честные: `acceptance.md` сам
  фиксирует красные `fmt`/`clippy` и отсутствие отчётов 72h-G/72h-I.

## Итог

Критического и утечек (ресурсных или данных) в коде волны 17 не найдено.
Но есть операционные находки: два красных CI-гейта (`fmt` — с 23 новыми
блоками от самой волны; `clippy` — долг более ранних волн). Функциональная проверка:
`cargo check -p gearport-cli -p gearport-migrate --tests` — EXIT 0;
`test -p gearport-cli` — зелёный; `test -p gearport-migrate` — 102/102;
`python -m unittest tools.tests.test_vendor_autostart_audit` — 33/33.

Рекомендации для wave18: прогнать `cargo fmt --all` и закрыть 23 блока в
`lgs_plan.rs`/`receiver.rs`; решить судьбу `clippy`-долга в
`sqlite_ro.rs`/`plan.rs`/`convert.rs`; выровнять обработку ошибок
`open_hidpp` в `discover_receivers`.