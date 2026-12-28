# Отчёт: WP7 — roundtrip-тест конвертации (72h, D-w4, ветка `wave15/w4`)

Дата: 2026-12-28. Зона: `crates/gearport-migrate/**`.
Проверка: `cargo-msvc.cmd test -p gearport-migrate` — 90/90 зелёные.

## Что сделано

1. Тесты `dual_device_roundtrip_keeps_every_field` и
   `verified_binding_conflict_is_reported_not_dropped` (в `src/convert.rs`,
   модуль `tests`): синтетическая БД с двумя устройствами — G502 X
   (мышь) и G710 (клавиатура), два профиля, слот без карточки,
   конфликтная привязка в двух профилях. Цепочка:
   `plan()` -> `convert()` -> `to_toml()` -> `from_toml()` ->
   сверка всех полей (классы, `model_id`, привязки, `None`-карточка,
   `unmapped_assignments`, заметки).

2. Исправлены две найденные потери (по одной на файл):

   - `plan.rs` (`plan_type`): класс устройства не тестировался и не
     переносился — `KEYBOARD` и любой непустой `type` схлопывался
     в `"unknown"`, что съедало идентичность G710. Теперь `MOUSE` ->
     `"MOUSE (lightspeed)"`, пустой `type` -> `"unknown"`, прочие
     классы хранятся дословно.
   - `convert.rs` (конфликты): две карты, привязанные к одной и той же
     `ButtonId` в разных профилях, молча перезаписывали друг друга.
     Теперь первое значение сохраняется, а о съёмленном идёт заметка в
     в `notes` (строка вида `конфликт G6 ...`), так что
     потеря видна в отчёте.

## Чем проверено

- `cargo-msvc.cmd test -p gearport-migrate` — 90/90 (либ-тесты +
  док-тесты), 0 провалов.
- Прежние тесты `toml_round_trip`, `output_never_leaks_secret_values`
  и обвязка `plan`-модуля не задеты и проходят.

## Модель, план и статус

Модель: qwen4. План — `docs/plan-72h-review-2.md` ( WP7).
Ничего не пушилось, ветка `wave15/w4`, изменены только файлы внутри
`crates/gearport-migrate/`.

## Коммит

`wave15: migrate-roundtrip` (см. `git log`).