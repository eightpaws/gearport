# Ревью волны 12 (до и включительно da0ba1fd)

Дата: 2026-12-28. Worktree: `D:\work\gearport-wt\w5`, ветка `wave13/w5`.
Метод: чтение диффов `git show` по каждому коммиту, целевые тесты
(Rust) и `python -m unittest` для Python-инструментов. Код не менялся.

## Область ревью

| Коммит | Тема | Дифф |
|---|---|---|
| 2e45598a | wave12: usbpcap-tests | tools/usbpcap_g710_parse.py: приём BE-магии, сравнение LE/BE-вариантов; +11 тестов |
| 983f98e6 | wave12: gshift-dpi-impl | gearport-core: `GamingLayout::default_dpi_index`, `default_dpi()`, тест |
| b5582a5c | wave12: devices-receiver-slots | gearport-cli: `ReceiverSlotEntry`, слоты приёмника в `--json`, 3 теста |
| d8c8e620 | wave12: migrate-convert | gearport-migrate: `convert::` (план -> TOML, schema 11), +5 тестов |
| 411dfeb2 | wave12: g710-dryrun-writer | gearport-legacy: `writer::` (планировка, симулируемое устройство, 20 тестов) |
| 8a7bb2a4 | wave12: desktop-brand-wire | desktop: `brand::{APP_ID, APP_NAME}` вместо литералов, тест брендинга |
| 895b952d | wave12: review-wave11 | документ — отчёт ревью волны 11 |

## Результаты проверок

Сборка и тесты через `D:\work\gearport\cargo-msvc.cmd` (MSVC, stable):

- `cargo test -p gearport-migrate convert` — 7 passed;
- `cargo test -p gearport-core gaming` — 26 passed;
- `cargo test -p gearport-legacy` — 54 passed;
- `cargo test -p gearport-cli devices` — 34 passed;
- `cargo test -p gearport-desktop brand` — 1 passed;
- `python -m unittest tests.test_usbpcap_g710_parse` (запуск из `tools/`) — 34 tests OK.

Предупреждение сборки единственным: `unused field 'description' in workspace.package`
(общее, не из волны 12).

## Находки

### Critical / High

Не найдено.

Утечек секретов не обнаружено:

- `convert.rs` строит вывод из `MigrationPlan`, где значения-секреты уже
  маскируются (`plan.rs`: `name_is_secret` -> fingerprint). Тест
  `output_never_leaks_secret_values` подтверждает отсутствие
  `SN-SECRET-VALUE` / `SIG-SECRET-VALUE` в вырабатываемом TOML.
- `devices.rs`: `SerialPolicy::Suppress` по умолчанию — серийник не
  попадает в `--json`. Тесты `serial_matches_devinfo_contract_by_default`,
  `serial_survives_when_explicitly_included` и
  `redacted_marker_is_stable_and_distinct` покрывают все три политики.
- `usbpcap_g710_parse.py` выводит только payload-гекс отчётов; учётных
  данных не несёт.

### Medium

1. `crates/gearport-migrate/src/convert.rs` — `CONVERT_SCHEMA_VERSION: u32 = 11`
   это зеркало `gearport_core::config::SCHEMA_VERSION = 11` с комментарием
   «синхронизация на вызывающем коде». Номер схемы формата — дублируемое
   решение; при повышении схемы в `gearport-core` легко рассинхронизировать.
   Варианты: импортировать `gearport_core::config::SCHEMA_VERSION` напрямую
   (зависимость `toml` уже добавлена в `gearport-migrate/Cargo.toml`), либо
   завести ребив-тест на равенство двух констант.
2. `crates/gearport-cli/src/cmd/devices.rs` — `slot_device_id` индексирует
   `&device_id[4..]` без проверки длины; функция публичная и может
   запаниковать на строке короче 4 символов. В текущем вызывающем коде
   (`parse_receiver_slots`) длина проверяется до вызова, так что это
   вопрос прочности API, а не активный баг.

### Low

1. `crates/gearport-core/src/binding/gaming.rs` — `G502_X_LIGHTSPEED`
   имеет `default_dpi_index = 2`, задокументированный («третий уровень
   вычитан из ROM-профиля 1») и закрытый тестом
   `g502x_boots_on_its_third_dpi_level`. Если индекс выйдет за пределы
   `stock_dpi_presets`, `default_dpi()` вернёт `None` молча; тест
   `every_dumped_layout_boots_on_a_rung_of_its_own_ladder` этот случай
   косвенно покрывает. Риск низкий.
2. `crates/gearport-legacy/src/writer.rs` — `SimulatedDevice::get_report`
   всегда возвращает последний записанный байтовый отчёт; для dry-run
   этого достаточно, но это не модель повторного чтения реального устройства.
3. `8a7bb2a4` — ключ локали `about_gearport` оставлен как есть при
   переходе на `brand::APP_NAME`; чисто косметика (ключ не пользовательский).
4. `tools/usbpcap_g710_parse.py` — при обрезанном теле пакета
   `parse_usbpcap_header` отдаёт частичный payload без пометки, а
   `iter_packets` на обрезанном хвосте молча останавливается. Для
   диагностического инструмента допустимо, но `--json` может содержать
   виртуально обрезанную запись без признака.

## Вердикт

Волна 12 целевая: все 7 коммитов покрыты тестами, секретная линия
(маскирование в плане, `SerialPolicy::Suppress` по умолчанию) подтверждена
тестами. Замечаний уровня critical/high нет; два medium (зеркало версии
схемы и хрупкий `slot_device_id`) — на усмотрение мейнтейнера, формулировки
готовы для правки в волне 13.