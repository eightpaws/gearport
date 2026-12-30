# Wave 46 — поиск ошибок: отчёт

Дата: 2026-12-29. Worktree: `D:\work\gearport-wt\w8`, ветка `wave46/w8`.
Задача: найти реальные ошибки в `gearport-core` (`battery_health.rs`,
`macros.rs`, `config/device.rs`, `config/per_device.rs`, `binding/*`),
`gearport-device-registry` (`category.rs`) и `gearport-device` (`write/litra.rs`).
Код не изменялся — только отчёт.

## Итог: 0 подтверждённых ошибок

Ни одна из гипотез (деление на ноль, переполнение, ложные пороги, потеря
данных при миграции/сериализации, паника на пустом/неполном вводе, неверные
HID++-коды, единицы/диапазоны) не подтвердилась.

## Верификация

1. Статический анализ (tcp grep / чтение): арифметические операции,
   `unwrap()/expect()/panic!/unreachable!` и объявления `&str`-парсинга в
   целевых файлах; индексы и арки функций `estimated_cycles`,
   `level_span_pct`, `normalized_pct` (battery_health.rs:143, 197, 243).
2. Анализ миграции/сериализации `config/device.rs` (`RawDeviceConfig →
   DeviceConfig`, строки 753–923): приоритет «v2 `bindings` > `gesture_bindings`
   > `button_bindings»` ре-домашивается до `button_bindings`, `GestureButton`
   осознанно не берёт `Single` (комментарии 855–875), `disabled_keys`,
   `keypad_pages`, `host_switch_targets` покрыты тестами (951–982).
3. `key_combo.rs`: `has_shift` (строка 211) — битовый флаг; парсер токенов
   и ключей не паникует на неизвестном тексте (тесты 596+).
4. Тесты (через `D:\work\gearport\cargo-msvc.cmd`, MSVC):
   - `gearport-core --lib`: 565 / 565 ok
   - `gearport-device-registry --lib`: 38 / 38 ok
   - `gearport-device --lib`: 909 / 909 ok (итого 1512)

## Вывод

Проверенные модули: без подтверждённых ошибок. Ложные срабатывания
закрыты `clamp`/`saturating_*`/`min`/`max`-гардами и закреплены
существующими тестами.