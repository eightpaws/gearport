# 72h-C-w2 (WP2, 72h): реальные проблемы из 72h-F-live / 72h-C-w9

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w2`, ветка `wave10/w2`.
Сборка/тесты — только `D:\work\gearport\cargo-msvc.cmd`.

## Задача

Прочитать `docs/reports/72h-F-live.md` и `docs/reports/72h-C-w9.md`,
исправить реальные проблемы в `crates/openlogi-cli/src/cmd/devices.rs`
и `diag*.rs`, добавить тесты.

## Проверка претензий отчётов

1. **72h-F-live**: `select_device` берёт только `online`-устройства;
   офлайн G502 X падает с «no online HID++ device». Это запланированное
   поведение (тест `offline_device_is_ignored` в `diag.rs` его фиксирует),
   не дефект — исправлению не подлежит.

2. **72h-C-w9**: предупреждение `unused field description in
   workspace.package` — корневой `Cargo.toml`, вне зоны задачи;
   не исправляется (фиксировано в отчёте w9, остаётся зафиксированным).

3. **72h-C-w9** подтверждает вывод `devices --json` — форма документа,
   приватность и `firmware: null` соответствуют контракту.

## Реальные проблемы, найденные при чтении кода

Оба отчёта «оправданы» (код не меняли), но живые данные вскрыли три
дефекта, которые отчёты не заметили:

### 1. `devices.rs`: офлайн-устройство тянуло за собой батарею

`paired_row` копировал `paired.battery` без учёта `online`. Контракт
`devinfo-contract.md` §3: `online: false` ⇒ `battery: null`; и
`DeviceRow::battery` сам документирован как «`null` when the device is
offline». Среди парных устройств с кэшированным последним-good зондом
(спящая мышь) строка показывала устаревший уровень батареи как живой —
в точности тот сценарий, что виден в 72h-F-live (офлайн G502,
`battery: null` — сегодня повезло, у прошлых прогонов w7 — было `25%`).
Исправлено: `battery: paired.online.then(|| paired.battery.clone())`.

### 2. `diag/features.rs`: фолбэк-маршрут адресовал приёмник, а не устройство

`sections()` при `DeviceRoute::for_slot() == None` (приёмник без UID,
не direct-слот) строил `Direct { vendor_id: <приёмник>, product_id:
<приёмник> }` — то есть зондировал сам *приёмник*, а не спаренное
устройство, и показывал его таблицу фич. `diag.rs::online_candidates`
в том же случае пропускает устройство с `tracing::warn!` — это
существовавший в одной кодовой базе источник истины. Исправлено:
`sections()` теперь пропускает нерезолвящееся устройство так же,
как `online_candidates`.

### 3. `devices.rs`: таблица печатала уровень батареи с заглавной буквы

`print_rows` выводил `battery={:?}` → `battery=Good`, тогда как JSON
(`serde(rename_all = "lowercase")`) и `list` (`LowercaseDebug`) —
`good`. Один и тот же инвентарь давал два разных набора слов.
Исправлено: вынесен `battery_note()`, печатающий нижний регистр.

## Что сделано (файлы)

- `crates/openlogi-cli/src/cmd/devices.rs`
  - `paired_row`: батарея только у `online`-устройства (дефект 1);
  - `print_rows` + `battery_note()`: нижний регистр в таблице (дефект 3);
  - 3 новых теста:
    `an_offline_paired_row_carries_no_battery_reading`,
    `an_online_paired_row_keeps_its_battery_reading`,
    `the_table_battery_suffix_is_lowercase_like_the_json`.
- `crates/openlogi-cli/src/cmd/diag/features.rs`
  - `sections()`: пропуск нерезолвящегося маршрута вместо фантомного
    `Direct` на приёмник (дефект 2);
  - 2 новых теста: `an_unresolvable_route_is_skipped_not_fabricated`,
    `a_direct_device_stays_a_section`.

## Чем проверено

- `... cargo-msvc.cmd test -p openlogi-cli` — 246 passed, 0 failed
  (241 до правок, +5 новых); doc-tests 0/0.
- `... cargo-msvc.cmd test -p openlogi-cli devices` — 31 passed.
- `... cargo-msvc.cmd clippy -p openlogi-cli --all-targets` — предупреждений
  в `openlogi-cli` нет. Прямой прогон `-D warnings` падает на
  предсуществующих 10 предупреждениях `gearport-migrate` (проверено
  `git stash`: краснеет и на чистом дереве) — вне зоны задачи.
- `cargo-msvc.cmd run -p openlogi -- devices` / `devices --json` /
  `diag mouse-buttons --slots` — exit 0, вывод соответствует
  контракту (3 устройства: C547, офлайн G502 X LS — `battery: null`,
  камера C310; `private_suppressed: true`).
- `cargo fmt --check`: `devices.rs` и `features.rs` чистые; оставшийся
  дрейф — `cmd/diag/mouse_buttons.rs` и `lib.rs` (предсуществующий,
  файлы не тронуты; CRLF-внезапность основного дерева не даёт
  переформатировать их без спама в диффе).

## Итог

- 3 реальных дефекта исправлены в зоне задачи; все зафиксированы
  тестами (5 новых).
- Претензии обоих отчётов проверены: 72h-F-live — поведение
  `select_device` корректно по контракту, правки не требует;
  72h-C-w9 — замечания вне зоны задачи (корневой `Cargo.toml`).
- Коммит: `wave10: devinfo-live-fixes`.