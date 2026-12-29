# Wave 48 / W4 — исправление советов (gearport-advice + CLI advice)

Дата: 2026-12-29. Ветка: `wave48/w4`. Область: `crates/gearport-advice`
(`src/search.rs`, `src/validate.rs`, `src/lib.rs`, `data/*.json`) и
`crates/openlogi-cli/src/cmd/advice.rs`.

Основание: `docs/reports/bugs-wave46-7-advice.md` (5 medium, 6 low; все
воспроизводимы). Исправлены все находки, на каждую добавлен тест.
Проверка: `cargo-msvc.cmd test -p gearport-advice -p openlogi-cli`.

---

## Что исправлено

### M1 (medium) - `matched_devices` завышался при `--topic`
`crates/openlogi-cli/src/cmd/advice.rs`: `matched_devices` строится из
фактически выданных `items` (`distinct_devices(&items)` вместо
`distinct_devices(&selections)`); файл, у которого фильтр оставил ни одного
пункта, в список не попадает. Документация поля и комментарий обновлены.
Тест: `matched_devices_reflect_emitted_items` (только `--topic snapshot` ->
`["c310"]`; `кабел` + `--topic battery` -> устройства только из `items`).

### M2 (medium) - `mic-c310.json` регистрировал `046d:081a`, который сам файл опровергает
`data/mic-c310.json`: ключ `046d:081a` убран из `matches` - сам файл
говорит «Нет: ... гипотеза, не полагайтесь на поиск по нему», поэтому
ключ-самоотмена удалён. Тема остаётся доступной через слово-поиск:
«Точно ли 046d:081a - это C310?» по-прежнему находится по `046d:081a`.
Тесты: `unconfirmed_vid_pid_is_not_a_match_key` (lib),
`match_keys_are_real_device_ids` (CLI).

### M3 (medium) - «полный цикл заряд/разряд» против «не разряжать Li-Po в ноль»
`data/g502x.json` items[8]: совет «Калибровка - полный цикл заряд/разряд»
заменён на «Глубокий разряд Li-Po прямо вреден - разряжайте батарею не в
ноль»; шаг «Калибровка: полный цикл заряд-разряд» - «Не разряжайте Li-Po
в ноль: глубокий разряд вреден; контроль уровня по проценту». Формулировки
items[6] («Калибровки и «оздоровления» в проекте нет») и items[8]) теперь
согласованы. Тест: `battery_advice_avoids_deep_discharge` - ни в одном
файле больше нет «полный цикл», g502x обязана предупреждать о глубоком
разряде.

### M4 (medium) - `g710.json` не регистрировал свой USB-ID
`data/g710.json`: в `matches` добавлен `046d:c24d` (ID фигурировал в тексте
файла и в `gearport-legacy`). `by_device("046d:c24d")` больше не зависит от
случайного слово-поиска. Тесты: `g710_registers_its_own_vid_pid` (lib),
`match_keys_are_real_device_ids` (CLI).

### M5 (low) - `common.json`: голый VID `046d` в `matches`
`data/common.json`: ключ `046d` (вендорный префикс, не идентификатор
устройства) убран; документация `matches` («алиасы и `vid:pid`») теперь
соблюдается во всех файлах. Тесты: `matches_have_no_bare_vendor_id`
(инвариант по всем файлам), `match_keys_are_real_device_ids` (CLI).

### M6 (low) - `is_key` и текст ошибки о charset
`src/validate.rs`: сообщение об ошибке приведено в соответствие
реализации - `[a-z0-9:/_-]` (было `[a-z0-9:-]`, хотя `_` и `/` разрешены);
doc-комментарий `is_key` обновлён. Тест:
`is_key_charset_matches_the_error_message`.

### M7 (low) - `046d:409f` - wpid, а не USB `vid:pid`
`data/g502x.json` items[9]: добавлена пометка «Ключ `046d:409f` в
`matches` - это wpid (модельный ID), а не USB `vid:pid`: на проводе виден
ресивер `046d:c547`». Ключ-алиас оставлен (намеренный, зафиксирован
тестами `search_finds_g502x_by_vid_pid` (lib) и
`search_in_embedded_base_finds_g502x` (CLI)); теперь он помечен в данных.
Тест: `g502x_marks_409f_as_wireless_wpid`.

### M8 (low) - `--redact-serial` не менял вывод
Флаг оставлен как часть единого контракта CLI (`mic`/`devices`), но
поведение задокументировано (doc-комментарий: у базы советов нет приватных
значений, вывод не меняется) и зафиксировано тестом
`redact_serial_keeps_output_identical`: JSON-вывод с `--redact-serial`
байт-в-байт равен выводу по умолчанию.

### M9 (low) - две семантики поиска: библиотека (подстрока) против CLI (слова)
`src/search.rs`: `search()` теперь единый каскад как в CLI `advice`:
`by_device` -> `by_words` (все слова в одном пункте) -> `by_substring`
(завершающий фильтр). Мультисловный запрос «сменить dpi» больше не пуст в
инспекторе; GUI и терминал согласованы. Тесты:
`search_multiword_matches_like_cli`,
`search_prefers_device_then_words_then_substring`.

### M10 (low) - «нет советов по ``» и падеж в c547
`crates/openlogi-cli/src/cmd/advice.rs`: `no_advice_error` не печатает
«по ``» при пустом запросе (только тема -> «нет советов по теме `...`»).
`data/c547.json` items[18]: «Заряжайте мышь кабелю USB-C» -> «Заряжайте
мышь кабелем USB-C». Тесты: `empty_query_error_has_no_empty_quotes` (CLI),
`c547_battery_step_wording_is_correct` (lib).

### M11 (medium) - команды и флаги, которых нет в CLI
`data/c310.json`: `openlogi camera <control> <value>` -> `openlogi camera
set <control> <value>` (items[0], [10], [17]); `openlogi camera zoom 50` /
`openlogi camera exposure 50` -> `camera set zoom 50` /
`camera set exposure <value>`; `--include-serial` -> `--include-private`
(items[2]) и `--include-private`/`--redact-serial` (items[15]);
справочник имён контролов -> `openlogi camera set --help`. Тест:
`advice_data_references_real_cli_surface` - `camera set zoom 50` и
`devices --include-private`/`--redact-serial` разбираются, `camera zoom 50`
и `devices --include-serial` - нет.

---

## Проверка

- `cargo-msvc.cmd test -p gearport-advice -p openlogi-cli` - зелёные,
  включая новые регрессионные тесты: в `gearport-advice` -
  `unconfirmed_vid_pid_is_not_a_match_key`,
  `g710_registers_its_own_vid_pid`, `matches_have_no_bare_vendor_id`,
  `battery_advice_avoids_deep_discharge`, `g502x_marks_409f_as_wireless_wpid`,
  `c547_battery_step_wording_is_correct`,
  `is_key_charset_matches_the_error_message`,
  `search_multiword_matches_like_cli`; в `openlogi-cli` -
  `matched_devices_reflect_emitted_items`, `redact_serial_keeps_output_identical`,
  `empty_query_error_has_no_empty_quotes`, `match_keys_are_real_device_ids`,
  `advice_data_references_real_cli_surface`.
- Данные: `grep` по `data/*.json` - нет `046d:081a` в `matches`, нет
  `--include-serial`, `camera zoom`, `camera exposure`, «полный цикл»,
  «кабелю USB-C» в шагах.
