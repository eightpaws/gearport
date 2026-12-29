# Wave 47: исправление Находки 1 (High) - переполнение u8 в `decode_gkey_mapping`

Дата: 29.12.2026. Ветка: `wave47/w2`. Источник: `docs/reports/bugs-wave46-4-legacy.md`,
Находка 1 (High).

## Что исправлено

`decode_gkey_mapping` (`crates/gearport-legacy/src/mapping.rs`) вычислял ключ
записи как `key + 1`, где `key = u8::try_from(index)`. Страж отклонял только
`index >= 256`, но при `index == 255` выражение `key + 1 = 256` переполняло
`u8`: в debug-сборке - паника `attempt to add with overflow` (прямое нарушение
контракта крипта "malformed payload -> `LegacyError`, никогда не паника"),
в release - молчаливое заворачивание в `key = 0`.

Исправление: ключ вычисляется как `u8::try_from(index).ok().and_then(|k|
k.checked_add(1))` и при невозможности нумерации возвращается
`LegacyError::BadLength { expected: GKEY_COUNT * MAPPING_ENTRY_LEN, got:
payload.len() }` - тот же класс ошибки, что и для существующих нарушений
длины. Это согласуется со стражем `encode_gkey_mapping` (`encode.rs:57`),
который отклоняет таблицы больше `GKEY_COUNT` записей.

## Границы после исправления

- `index <= 254`: декодируется, `key = index + 1` в диапазоне 1..=255
  (проверено тестом `accepts_index_254_with_key_255`: 255 записей,
  `mapping[254].key() == 255`).
- `index == 255` (256 записей, 512-байтный payload): теперь
  `Err(BadLength { expected: 12, got: 512 })` вместо паники (debug) и
  вместо `key = 0` (release).
- `remap_table_from_usages` с 256 usage: та же ошибка
  (`remap_table_from_usages_rejects_more_than_255_usages`); путь
  `g710 remap` и `G710Request::Remap` получают чистый отказ без паники
  внутри `spawn_blocking`.

## Соседняя арифметика - проверена, не тронута

Поиск `+ 1`, `<<`, `>>`, `try_from` по `crates/gearport-legacy/src`:

- `events.rs:52-53` - `code - 0x01 + 1` внутри гарантированно совпадающих
  range-матчей (`0x01..=0x06`, `0x11..=0x13`), переполнения нет.
- `led.rs:37`, `encode.rs:81` - сдвиг `<< 4` после маски `& 0x0f`, результат
  в 0..=0xf0, вне `u8` не выходит.
- `control.rs:623` - `0x01u8 << (layer - 1)`: `layer` валидирован в `1..=3`.
- `control.rs:301` - `Vec::with_capacity(len + 1)` на `usize`, не переполняется.
- Единственное место переполнения было `mapping.rs:71`, исправлено.

## Тесты

Новые тесты в `crates/gearport-legacy/src/mapping.rs`:

- `rejects_at_index_255_instead_of_overflowing_the_key` - 256 записей ->
  `BadLength`, без паники.
- `accepts_index_254_with_key_255` - граница: 255 записей, `key() == 255`.
- `remap_table_from_usages_rejects_more_than_255_usages` - путь
  `remap_table_from_usages` на 256 usage -> `BadLength`.

Прогон (только `D:\work\gearport\cargo-msvc.cmd`, из корня ворктри):

- `cargo-msvc.cmd test -p gearport-legacy`: 126 unit + 5 decode_corrupt +
  6 fixture_evidence + 6 fixture_parsers + 3 replay = все прошли, 0 failed
  (2 hardware-теста ignored как прежде). Тест `fully_random_ids_and_payloads_
  never_panic` и `corrupted_documented_records_never_panic` - тоже зелёные.
- `cargo-msvc.cmd clippy -p gearport-legacy --all-targets -- -D warnings`:
  чисто.

## Коммит

`wave47: fix-legacy-overflow` - `crates/gearport-legacy/src/mapping.rs`
(исправление + 3 теста) и этот отчёт.