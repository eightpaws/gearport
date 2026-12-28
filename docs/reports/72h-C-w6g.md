# Отчёт WP (72h-C-w6g): спека слотов ресиверов

Дата: 28.12.2026. Ветка: `wave9/w6`, worktree `D:\work\gearport-wt\w6`.

## Что сделано

Написана `docs/specs/receiver-slots.md` (329 строк): модель слотов
ресиверов, команды (регистры + нотификации), сессии, слои поверх,
риски, кандидаты на доработку, источники с точками кода. Код не
менялся; файлы вне зоны не тронуты.

Основное (содержание спеки):

- Замечание к постановке: крейта `openlogi-receiver` в репозитории
  нет (проверено по `Cargo.toml`). Логика распределена по
  `openlogi-device-registry` (идентичности), `openlogi-core/hid`
  (адресация `DeviceRoute`), `openlogi-device` (сессии, фазы),
  `openlogi-hidpp` (протокол).
- Реестр `RECEIVERS` - 14 записей, таблица бренд/протокол/
  подтверждение; `pairing_slots()`: Bolt/Unifying = `Some(6)`,
  Nano/Lightspeed = `None` (намеренно, зафиксировано тестом).
- Модель слотов: `DeviceRoute::{Bolt, Unifying, Direct, RawHid}`,
  `device_index() = slot` (или `0xff` для `Direct`),
  `for_slot()` с дефолтом `Bolt` для неизвестного PXM,
  инвентарь два-источника (arrival-catalog + `get_device_pairing_
  information` по слотам), `PairedDevice` (wire-тип).
- Команды: `0xb2` (USD), `0xc0` (Bolt discovery), `0xc1` (Bolt
  pair), `0x41/0x4a/0x4d/0x4f/0x53/0x54` - нотификации с разбором
  байтов; таймауты сессии (90/30/2 с); `unpair` по
  маршруту; `ReceiverSelector`; фаза регистров (10 с).
- Слои поверх: агент (`AlreadyActive`, `ReceiverBusy`), IPC
  (`PairingPhase`, `PairingUpdate`, `PairingFailure`),
  `Settings -> Receivers` (`SlotOccupant`, `OldPairing`),
  `openlogi list` (печатает только спаренные).
- C547: реестр + `72h-C-w6e.md` (слот 1, G502 X, wpid 409f);
  `pairing_slots() = None` - слот-ёмкость не записана.
- Кандидаты: пер-пID-ёмкость слотов; `--all-slots` в CLI;
  терминология «слот» vs `0xff`; сломанный `receiver:{uid}:slot:{n}`
  ключ при смене `uid`; авто-проверка живого C547.
- Риски: правило «RECEIVERS - только с источником»;
  неизвестный PXM -> Bolt; `0xff`; append-only wire; гонка
  за регистры (описана в `host_lock.rs`); Solaar-факты; G HUB
  (в этой сессии `lghub_agent` запущен).

## Чем проверено

1. Чтение кода (факты спеки - из первоисточников):
   - `crates/openlogi-device-registry/src/receiver.rs` -
     `RECEIVERS` (14 записей, таблица), `pairing_slots()`,
     `find_receiver`, 30 тестов крейта;
   - `crates/openlogi-core/src/hid/route.rs` - `DeviceRoute`,
     `device_index`, `for_slot`, `receiver_display_name`;
   - `crates/openlogi-core/src/hid/pairing.rs` - `ReceiverSelector`,
     `PasskeyMethod`, `PairingError`;
   - `crates/openlogi-core/src/device.rs` - `ReceiverInfo`,
     `PairedDevice` (`slot` 1..=6, `wpid`, `online`,
     `settings_revision`, `hidpp10`);
   - `crates/openlogi-device/src/pairing.rs` - `run_pairing`,
     `pair_bolt_device`, `unpair`, `RECEIVER_INDEX = 0xff`,
     таймауты `SESSION_TIMEOUT = 90`, `DISCOVERY_TIMEOUT = 30`,
     `LOCK_CONFIRMATION_TIMEOUT = 2`;
   - `crates/openlogi-device/src/pairing/registers.rs` - `0xb2`,
     `0xc0`, `0xc1`, `PAIRING_NOTIFICATIONS`,
     `TooManyDevices -> ReceiverFull`;
   - `crates/openlogi-device/src/pairing/notification.rs` -
     `0x41/0x4a/0x4d/0x4f/0x53/0x54`, формат `payload[0]` = адрес,
     `slot = p[8]` для `0x54`;
   - `crates/openlogi-hidpp/src/receiver/` - `Bolt`, `Unifying`,
     `get_device_pairing_information` (`0x50 + (device & 0x0f)`);
   - `crates/openlogi-device/src/channel/route.rs` -
     `open_route_channel`, «чужая фаза - мимо»;
   - `crates/openlogi-device/src/host_lock.rs` -
     `RECEIVER_REGISTER_TIMEOUT = 10 s`, `ReceiverRegisterPhase`,
     описание гонки;
   - `crates/openlogi-agent/src/pairing.rs` - агент-сторона;
   - `crates/openlogi-ipc/src/ipc.rs` - `PairingPhase`,
     `PairingUpdate`, `PairingFailure` (12 + `ReceiverFull`);
   - `crates/openlogi-desktop/src/state/receivers.rs` +
     `windows/settings/receivers.rs` - `ReceiverSlots`,
     `SlotOccupant::{Empty, Device, OldPairing}`;
   - `crates/openlogi-hid/src/transport/tests.rs` -
     `LIGHTSPEED_CHILD` (`C547 -> 407C`);
   - `Cargo.toml` - отсутствие крейта `openlogi-receiver`;
   - `docs/PAIRING.md`, `docs/specs/g502x-live-checklist.md`,
     `docs/reports/72h-C-w6e.md` - реальное поведение C547.
2. Коммит `56d986f8` («feat(gui): list every receiver slot in
   Settings (#1804)») - источник для раздела про `Settings ->
   Receivers`.
3. `D:\work\gearport\cargo-msvc.cmd test -p
   openlogi-device-registry` - 30/30 зелёные (включая
   `pairing_slots_are_recorded_only_where_the_family_fixes_them`).

## Ограничения

- Живой прогон C547 в этом окне не выполнялся: мышь в спячке, G HUB
  запущен - трогать без отдельной команды нельзя (то же ограничение
  и в `72h-C-w6e.md`).
- Значения «из реестра» (таблица бренд/протокол) взяты из
  комментариев `receiver.rs` как есть; спека не претендует на
  перепроверку протокольных фактов на железе.
- Код не менялся - компиляция не требовалась; единственный прогон
  - тесты `openlogi-device-registry`.

## Итог

`docs/specs/receiver-slots.md` - готов, 329 строк, 8 разделов;
коммит `wave9: receiver-slots`.