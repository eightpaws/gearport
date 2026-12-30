# WP3 (72h, w3): спецификация `receiver-pairing-protocol.md` — пакеты, таймауты, слоты, dry-run

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w3`, ветка `wave19/w3`.
Сборка/запуск — только `D:\work\gearport\cargo-msvc.cmd`.

## Что сделано

Написана спека `docs/specs/receiver-pairing-protocol.md` по коду
`gearport-device` (без правок кода):

1. **Регистры и байты** (`pairing/requests.rs`,
   `pairing/registers.rs`): `0xb2` `UNIFYING_PAIRING` (короткая
   запись), `0xc0` `BOLT_DISCOVERY` (короткая), `0xc1`
   `BOLT_PAIRING` (длинная, 16 байт); байты каждого запроса,
   различие порядка полей между семействами, `BOLT_PAIRING_AUTO_SLOT
   = 0x00`, адрес `RECEIVER_INDEX = 0xff`
   (`RECEIVER_DEVICE_INDEX` в `hidpp`);
   `ErrorType::TooManyDevices → PairingError::ReceiverFull`.
2. **Чтение слотов** (`slots.rs`): обход `1..=6` (`MAX_SLOTS`),
   `0xB5`-подиндекс `0x50 | (n & 0x0f)`, сигнатура `parse_pairing_reply`
   (нулевой `unit_id` → пустой слот), чтение имени (Bolt `0x60+`,
   два чанка 13/14 байт; Unifying `0x40+`, один чанк;
   `CODENAME_TIMEOUT = 250 ms`).
3. **Нотификации** (`pairing/notification.rs`): `0x41`
   (`established = (p[1] & 0x40) == 0`), `0x4a`, `0x4d` (ASCII-цифры
   или `MalformedPasskey`), `0x4f` (кадры адреса/имени), `0x53`,
   `0x54` (`p[0]==0x02` → слот из `p[8]`); `decode`
   (`payload[0]` — адрес, Solaar `data[k-1]`, дополнение нуля).
4. **Таймауты**: `SESSION_TIMEOUT` 90 с, `DISCOVERY_TIMEOUT` 30 с
   (значение в регистре), `LOCK_CONFIRMATION_TIMEOUT` 2 с,
   `RECEIVER_REGISTER_TIMEOUT` 10 с, `CODENAME_TIMEOUT` 250 мс.
5. **Сессия и фазы**: `SessionState` (BoltDiscovery/BoltPairing/
   UnifyingOpening/UnifyingPairing), `PAIRING_NOTIFICATIONS` и
   best-effort восстановление флага `0x00`, фазокректный `cancel`,
   `MalformedNotification` для невалидного пасс-кода; ловушки фаз
   со ссылками на тесты `pairing/tests.rs`.
6. **Выбор ресивера** и `ReceiverIdentityCache` (явный
   `ReceiverUid` не маскируется под другой товар).
7. **CLI dry-run** (`crates/gearport-cli/src/cmd/receiver.rs`):
   `receiver pair|unpair` печатают ровно байты `gearport-device`
   -энкодеров и не отправляют ничего; без `--dry-run` команда
   падает; правила парсинга; JSON-документ `schema_version: 1`.

## Чем проверено

- Тесты (только `D:\work\gearport\cargo-msvc.cmd`):
  - `cargo test -p gearport-device pairing` — 49 passed, 0 failed;
  - `cargo test -p gearport-device slots` — 29 passed, 0 failed;
  - `cargo test -p gearport-device host_lock` — 4 passed, 0 failed;
  - `cargo test -p gearport-cli receiver::tests` — 16 passed,
    0 failed.
- Живой прогон CLI (для сверки фактического вывода в спеке):
  `gearport receiver pair bolt|unifying --dry-run`,
  `gearport receiver unpair bolt|unifying --dry-run --slot N`,
  оба с `--json` — вывод совпал со спекой (`0xc0 short: 1e 01 00`,
  `0xc1 long: 01 00 aa bb cc dd ee ff 00 0a …`, `0xb2 short:
  01 00 1e` и т.д.).
- Ручная сверка байтов спеки с `pairing/requests.rs`,
  `pairing/notification.rs`, `slots.rs`, `host_lock.rs`;
  построчная проверка таблицы нотификаций по `parse_notification`.

## Ограничения

- Протокол — реверс-инжиниринг (Solaar + `hidpp 0.1.0` `0x41`);
  живых подтверждений на железе для C547 в этом дереве нет —
  кассеты фикстур и чек-лист `docs/specs/g502x-live-checklist.md`
  остаются арбитром.
- Код не менялся; спека не вводит новых инвариантов, только
  документирует существующие.

## Итог

- `docs/specs/receiver-pairing-protocol.md` — готова, 8 разделов,
  все факты подписаны тестами/файлами.
- Тесты зелёные (98 тестов по четырём прогонам).
- Коммит: `wave19: receiver-pairing-spec`.