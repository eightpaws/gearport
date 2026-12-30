# Отчёт WP2 (72h): слоты ресивера в `devices --json`

Дата: 2026-12-28. Ветка: `wave12/w2`. Зона: `crates/gearport-cli/src/cmd/devices.rs`.

## Что сделано

`gearport devices --json` (в коде — `gearport`) теперь выводит слоты
ресивера в строке `category: "receiver"`:

- Новое поле `slots` у `DeviceRow`:
  - `capacity: Option<u8>` — число парных слотов из реестра
    `gearport_device::ReceiverDescriptor::pairing_slots()`
    (`find_receiver(046d, pid).pairing_slots()`). Bolt (0xC548) и Unifying
    (0xC52B) — 6; Nano/Lightspeed (в т.ч. 0xC547) — `null` (реестр не
    фиксирует счёт, `receiver.rs::pairing_slots`).
  - `slots: [ { slot, product, online } ]` — слоты из `inventory.paired`,
    отсортированные по номеру: `slot: PairedDevice::slot`,
    `product: codename`, `online: PairedDevice::online`.
- Нересиверные строки (paired, standalone, camera, hid-only) несут
  `slots: null` — поле всегда присутствует в JSON.

Источники в зоне `gearport-device`: `pub use gearport_device::*` в
`gearport-hid` реэкспортит `find_receiver`/`ReceiverDescriptor`
(`crates/gearport-device/src/lib.rs:41-45`), `pairing_slots()` —
`crates/gearport-device-registry/src/receiver.rs:52`. Тот же API уже
используется `gearport-desktop/src/state/receivers.rs` — правило
single-source соблюдено: счётчик берётся из реестра, а не из
`gearport-hidpp::ReceiverInfo`, и не дублируется.

Табличный вывод (`print_rows`) не менялся — задача ограничена `--json`.

## Юнит-тесты (`cmd::devices::tests`, +4, всего 34 в фильтре `devices`)

1. `a_lightspeed_receiver_row_lists_paired_slots_without_a_recorded_capacity`
   — 0xC547: `capacity == null`, слоты [1,2] отсортированы, online берётся
   из `PairedDevice`.
2. `a_bolt_receiver_row_reports_the_recorded_pairing_capacity` — 0xC548:
   `capacity == Some(6)`, слот из инвентаря.
3. `only_receiver_rows_carry_slots_in_json` — JSON: у ресивера объект
   `slots`, у остальных строк `null`.

## Проверка

- `cargo-msvc.cmd test -p gearport-cli` — 262/262 passed, 0 failed.
- `cargo-msvc.cmd test -p gearport-cli devices` — 34/34.
- `cargo-msvc.cmd fmt -p gearport-cli -- --check` — для `devices.rs`
  дифф пуст (остался чужой дифф в `cmd/diag/mouse_buttons.rs`, не моя
  зона, не трогал).

## Ограничения / что не сделано

- C547 (Lightspeed): фактическая ёмкость слотов неизвестна реестру —
  в JSON `capacity: null`; отобразить только реально отпаренные слоты.
- Pinned-контракт `channel`/`wpid`/`model_id` из `devinfo-contract.md` §3
  не вводился — вне задачи волны, поле `slots` аддитивно.

## Как откатить

`git revert` коммита `wave12: devices-receiver-slots` (или `git checkout
-- crates/gearport-cli/src/cmd/devices.rs` до коммита — файлы не
коммитятся без явного действия).