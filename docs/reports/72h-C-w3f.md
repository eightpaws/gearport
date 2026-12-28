# Отчёт WP3 (72h-C-w3f): чистые энкодеры запросов ресивера

Дата: 28.12.2026. Ветка: `wave16/w3`, worktree `D:\work\gearport-wt\w3`.

Зона: `crates/openlogi-device/**` (подмодули `pairing`, `slots`); этот отчёт.

## Что сделано

### 1. Модуль `pairing::requests` — чистые энкодеры запросов ресивера

Новый модуль `crates/openlogi-device/src/pairing/requests.rs`. Ноль I/O:
`ReceiverRequest::encode()` и `slot_read()` — чистые функции, ничего не
отправляют на ресивер и ничего не записывают в устройство.

`ReceiverRequest` описывает все запросы, которые сессия паринга пишет в
регистры ресивера:

- `BoltDiscoveryStart` / `BoltDiscoveryStop` — окно discovery на регистре
  `0xC0` (`[timeout, action, 0x00]`, 3 байта);
- `BoltPair` — паринг найденного устройства на регистре `0xC1` (16 байт:
  `action=0x01`, `slot=0x00` (авто-назначение), адрес, аутентификация,
  энтропия);
- `BoltCancel` — отмена текущей пары (`0xC1`, `action=0x02`);
- `BoltUnpair` — снятие слота (16 байт, `0xC1`, `action=0x03`, слот);
- `UnifyingLockOpen` / `UnifyingLockClose` — замок Unifying на регистре
  `0xB2` (3 байта);
- `UnifyingUnpair` — снятие слота (3 байта, `action=0x03`).

`EncodedRequest` отдаёт зарегистри и байты `Short([u8; 3])` /
`Long([u8; 16])`; ширина регистра решает, какая форма записи нужна.
`slot_read(index)` — чистый расчёт саб-регистра `0x50 | (index & 0x0f)` и
параметров чтения `0x5N` в регистре `0xB5` для листинга слотов.

### 2. Единый владелец байтов

Байты запросов раньше собирались inline в сессии (`SessionState::open`,
`pair_bolt_device`, `cancel`, `unpair` в `pairing.rs`) и в `slots.rs`
(база `0x50`). После рефакторинга:

- все четыре пути записи в `pairing.rs` строят `ReceiverRequest` и шлют
  через новый `registers::send_request`, выбирающий форму записи по ширине;
- `slots::list_receiver_slots` берёт суб-регистр из `requests::slot_read`,
  дубликат `PAIRING_SUB_REGISTER_BASE` в `slots.rs` удалён.

Поведение байт-в-байт прежнее (характеризующие тесты сессии не
менялись) — байты запросов теперь описаны в одном владельце.

## Проверка

- `cargo-msvc.cmd test -p openlogi-device` — 891 passed, 0 failed
  (включая 7 тестов `pairing::requests`).
- Новые тесты (`pairing/requests.rs`):
  - `bolt_discovery_opens_with_its_window_and_stops_with_the_same_timeout`;
  - `bolt_pair_carries_the_address_authentication_and_entropy`;
  - `bolt_cancel_and_unpair_are_single_action_writes`;
  - `unifying_lock_and_unpair_are_three_byte_writes`;
  - `bolt_registration_requests_target_the_bolt_registers` и
    `unifying_registration_requests_target_the_unifying_register`
    (каждый запрос бьёт в свой регистр);
  - `slot_reads_walk_the_pairing_sub_register_window`
    (`1..=MAX_SLOTS`, нибл-маска, слот 16 → `0x50`).
- `cargo-msvc.cmd fmt -p openlogi-device -- --check` — чисто;
  `cargo-msvc.cmd clippy -p openlogi-device --all-targets -- -D warnings` —
  чисто (предупреждение про `workspace.package.description` — скрининг
  манаifestа, не крейт).

## Итог

`pairing::requests` — единственный владелец байтов запросов ресивера
(Bolt/Unifying discovery, pair, cancel, unpair) и расчёта чтения слотов
`0xB5/0x5N`. Тесты доказывают кодирование по константам; в железо ничего
не отправляется и в устройство ничего не записывается.