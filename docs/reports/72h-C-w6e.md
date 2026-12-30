# Отчёт WP4 (72h-C-w6e): чек-лист живой проверки G502 X через C547

Дата: 28.12.2026. Ветка: `wave6/w6`, worktree
`D:\work\gearport-wt\w6`.

## Что сделано

Написан `docs/specs/g502x-live-checklist.md` — пошаговый
чек-лист ручной проверки G502 X LIGHTSPEED (`046d:409f`)
через приёмник Logitech Lightspeed (`046d:c547`):
кнопки, 11 слотов `0x8110`, G-Shift, DPI, батарея. Для
каждого шага — команда, ожидаемый вывод и откат. Код не
менялся; никаких крейтов и файлов вне зоны не тронуто.

Состав спеки:

- § 0: факты окружения, проверенные на этом ПК;
- § 1: инвентаризация (`gearport list` / `devices` /
  `devices --json`);
- § 2: слот-спай кнопок (`diag mouse-buttons`), таблица
  из 11 слотов и их G-номера, HUB-конфликт, восстановление
  онбординг-режима;
- § 3: фича-тейбл (`diag features`) — сверка с кассетой
  `g502-x-lightspeed-001`;
- § 4: DPI — `diag dpi` (автоматический round-trip) и
  `api dpi --set/--save` с ручным откатом;
- § 5: G-Shift — путь через GUI (слой `Normal | G-Shift`)
  и `config.toml` (`bindings` + `gshift_bindings`),
  авто-включение хост-режима, откат через
  `config.toml.backup.*`;
- § 6: батарея — `diag battery`, сверка с `list`,
  состояние сна;
- § 7: итоговый откат; § 8: критерии приёмки;
  § 9: источники (строки кода, которые гарантируют
  каждый ожидаемый вывод).

## Чем проверено

1. Сборка: `D:\work\gearport\cargo-msvc.cmd build -p
   gearport` — `Finished dev profile ... in 33.70s`,
   `target\debug\gearport.exe`.
2. Железо на месте (только чтение, `Get-PnpDevice`):
   `USB\VID_046D&PID_C547` (`LIGHTSPEED Receiver`,
   `Status OK`), камера `046d:081b`; G HUB запущен
   (`lghub_agent`, `lghub_system_tray`, `lghub_updater`),
   что и зафиксировано в спеке как конфликт.
3. `gearport list` (агент не запущен):
   `(no agent reachable — reading hardware directly)`;
   приёмник виден, `slot 1 ○ G502 X LS (mouse, wpid=409f,
   battery=—)` — мышь в спячке, поэтому живые записи
   `diag *` дают `no online HID++ device found`; этот
   путь тоже занесён в чек-лист (шаг «разбудить мышь»).
   `gearport devices` / `devices --json`: `count: 3`,
   `source: "direct"`, `private_suppressed: true`.
4. Ожидаемые форматы вывода взяты из первоисточников:
   ..
   - `mouse_buttons.rs` — `slots: 11`, `host-mode
     mapping:`, `slot <n> (G<n+1>)`, `released`,
     `spy stopped, onboard mode restored`, условие
     `ButtonSpyError::HostMode`;
   - `dpi.rs` — `current DPI`, `writing DPI`,
     `read-back DPI`, `restoring DPI`, `✓ DPI round-trip
     OK`;
   - `battery.rs` — `device:` + одна строка сырых полей;
   - `features.rs` — таблица `idx | id | ver | flags`,
     `(N feature entries)`;
   - `gaming.rs` — `G502_X_LIGHTSPEED`: `model_keys
     ["0409f","1409f"]`, 11 слотов (снайпер — слот 4,
     «вперёд» — слот 5, `$G9` — цикление профилей),
     `stock_dpi_presets = [800, 1200, 1600, 2400, 3200]`,
     дефолт 1600; тест `g502_x_11_slots_round_trip_across_
     both_indexes` (`slots.len() == 11`);
   - `action.rs` — `Action::GShift` («G-Shift (Hold)»,
     `not_pickable`);
   - `detail.rs` — `gshift_layer_bar` (`Normal |
     G-Shift`) только для персистентного устройства с
     гейминг-лейаутом;
   - `config/device.rs` — `gshift_bindings:
     BTreeMap<ButtonId, Action>`, `onboard_memory`;
   - тесты `gshift_layer_roundtrips_and_needs_host_mode`,
     `gshift_is_held_only_by_a_plain_binding` —
     G-Shift требует `Binding::Single`.
5. Данные кассеты `fixtures/devices/g502-x-lightspeed-001/`
   (проверены `profile.json`, `manifest.json`,
   `cases/feature-table.json`, `raw-battery.json`):
   wpid `0x409f`, C547 слот 1, батарея 69 % / good /
   discharging, `dpi.current = 1600`, `onboard_profiles:
   true`.

Живой прогон `mouse-buttons`/`dpi`/`battery` в этом
окне не выполнялся: мышь в спячке, а трогать её и G HUB
(запуск/остановка) без отдельной команды не входило в
задачу; чек-лист написан так, что первый же шаг —
разбудить мышь.

## Открытые точки

- Полноценный живой прогон чек-листа откладывается до
  присутствия мыши вне сна и закрытого G HUB (это тело
  самого чек-листа).
- Кассета не фиксирует запись в `0x1004` / хост-режим —
  это подтвердит только живая машина.
