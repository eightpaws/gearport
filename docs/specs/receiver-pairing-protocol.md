# Протокол пейринга ресиверов (Logi Bolt / Unifying): пакеты, таймауты, слоты, план, dry-run

Дата: 28.12.2026, раздел о плане добавлен 28.12.2026 поверх кода
`d8f27873` (`wave21: receiver-pair-plan`). Ветка: `wave23/w3`,
worktree `D:\work\gearport-wt\w3`.
Статус: спецификация; код не менялся.

Область: `gearport-device` — энкодеры регистров ресивера
(`pairing::requests`), запись/чтение регистров и сессия
(`pairing::registers`, `pairing::notification`, `pairing.rs`),
чистый план пейринга и симулятор (`pairing::plan`), таблица слотов
(`slots.rs`). Соседние темы (адресация `DeviceRoute`,
реестр `\`046d:PXM\`, UI) живут в `docs/specs/receiver-slots.md`;
агент-оркестрация — в `docs/PAIRING.md`.

Все регистровые операции идут в `RECEIVER_INDEX = 0xff` — адрес
самого ресивера (`pairing.rs`, проверяется тестом
`receiver_family_follows_the_shared_protocol_registry`).

## 1. Регистры сессии

| Адрес | Имя (`pairing/registers.rs`) | Пайплайн |
|---|---|---|
| `0xb2` | `UNIFYING_PAIRING` | короткая запись, `[u8; 3]` |
| `0xc0` | `BOLT_DISCOVERY` | короткая запись, `[u8; 3]` |
| `0xc1` | `BOLT_PAIRING` | длинная запись, `[u8; 16]` |

`send_request` берёт `ReceiverRequest::encode()` → `EncodedRequest`
и выбирает форму по ширине пайлоада: `RequestPayload::Short` →
`write_register(0xff, …, [u8; 3])`, `RequestPayload::Long` →
`write_long_register(0xff, …, [u8; 16])`.

### 1.1 Байты запросов (`pairing/requests.rs`)

| Действие | Регистр | байты |
|---|---|---|
| `BoltDiscoveryStart` | `0xc0` | `[timeout, 0x01, 0x00]` |
| `BoltDiscoveryStop` | `0xc0` | `[timeout, 0x02, 0x00]` |
| `BoltPair` | `0xc1` | `[0x01, 0x00, address[6], authentication, entropy, 0…]` |
| `BoltCancel` | `0xc1` | `[0x02, 0…]` |
| `BoltUnpair` | `0xc1` | `[0x03, slot, 0…]` |
| `UnifyingLockOpen` | `0xb2` | `[0x01, 0x00, timeout]` |
| `UnifyingLockClose` | `0xb2` | `[0x02, 0x00, 0x00]` |
| `UnifyingUnpair` | `0xb2` | `[0x03, slot, 0x00]` |

Порядок полей у двух семейств различается: у Bolt `BoltDiscovery*`
таймаут стоит первым, у `UnifyingLock*` — последним. Это два разных
регистра, а не одна команда с двумя порядками.

`BoltPair`: `0x01` — действие «пейринг», `0x00` —
`BOLT_PAIRING_AUTO_SLOT` (автоматическое назначение слота; фикс
байт), `address` — 6-байтовый BTLE-адрес устройства,
`authentication` — битовое поле из обнаружения, `entropy` —
энтропия пары (клавиатура — 20 бит, остальное — 10,
`DiscoveredDevice::entropy`; сам ресивер назначает слот, как
показывает `0x54 p[0]==0x02` → слот из `p[8]`).

Ошибки: `ErrorType::TooManyDevices` мапится в
`PairingError::ReceiverFull` (тест
`a_full_receiver_is_its_own_failure`), остальные — в
`PairingError::Register(e)`.

### 1.2 Чтение слотов (`slots.rs`)

`list_receiver_slots` обходит `1..=MAX_SLOTS`, для каждого слота
читает `read_long_sub_register(0xff, 0xB5, 0x50 | (index & 0x0f),
[0x00, 0x00])` (`pairing::requests::slot_read`; база
`PAIRING_SUB_REGISTER_BASE = 0x50`, ниппел индекса маскируется).

- `paired = unit_id != [0; 4]` — байты 4–7 ответа, LE `u32`;
  `device_id = LE(u32)`. Тест `a_zero_unit_id_marks_the_slot_empty`.
- Ответ короче — парсер не паникует, слот деградирует в пустой
  (`a_truncated_reply_degrades_to_an_empty_slot_instead_of_panicking`).
- Имя читается вторым запросом `0xB5`, best-effort:
  - Bolt: `0x60 | (n & 0x0f)`, два чанка `[sub, chunk, len, …]`;
    `FIRST_CHUNK_NAME_BYTES = 13`, `SECOND_CHUNK_NAME_BYTES = 14`;
    второй чанк требует `second[1] == 0x02` (тест
    `an_unechoed_second_chunk_is_ignored`);
  - Unifying: `0x40 + (n - 1)` (`UNIFYING_CODENAME_BASE`), один
    чанк `[sub, len, …]` (тест `a_unifying_codename_has_no_chunk_byte`);
  - ошибка/UTF-8 → `None`; `CODENAME_TIMEOUT = 250 ms`.
- Если не прочитан **ни один** слот — `SlotsError::Register
  ("no pairing slot could be read")`.
- `MAX_SLOTS = BOLT_PAIRING_SLOTS = 6`
  (`gearport-device-registry`); согласие с реестром
  фиксируется тестом `the_slot_table_is_bounded_by_the_receiver_family_register`.

## 2. Нотификации ресивера (`pairing/notification.rs`)

`decode(&HidppMessage)` → `(device_index, sub_id, [u8; 17])`:
`payload[0]` — адрес кадра, `payload[k]` при `k ≥ 1` —
`Solaar data[k-1]`; короткий кадр дополняется нулями до 17 байт.
Нотификации принимаются только пока оба бита
`NotificationFlags` (`WIRELESS | SOFTWARE_PRESENT`, регистр `0x00`,
24-битное BE-слово) выставлены.

| `sub_id` | `Notification` | байты |
|---|---|---|
| `0x41` | `Connected { slot, established }` | `slot = device_index`; `established = (p[1] & 0x40) == 0` (бит 6 байта `p[1]` — «линк не установлен», офлайн) |
| `0x4a` | `UnifyingLock { open, error }` | `open = p[0] & 1`; `error = p[1]`, ненулевой → `PairingError::Device` |
| `0x4d` | `Passkey { digits, value }` | 6 байт `p[1..7]`, NUL-дополненные; пустые или не-ASCII → `MalformedPasskey` |
| `0x4f` | `DiscoveryInfo` / `DiscoveryName` | `p[2] == 0`: `counter = p[0] \| p[1] << 8`, `kind = p[4]`, `address = p[7..13]`, `authentication = p[15]`; `p[2] == 1`: `len = p[3]`, `name = p[4..4+len]` (обрезается по концу кадра, 13 байт) |
| `0x53` | `PairingError` | `error = p[1] != 0` |
| `0x54` | `PairingStatus` | `error = p[1] != 0`; `p[0] == 0x02` → `PairingSucceeded { slot: p[8] }` |

Пасс-код: `p[1..7]`, обрезка по NUL; пустой или не-ASCII →
`MalformedPasskey` — сессия **падает**, а не показывает «фиктивный»
код (тесты `parses_nul_padded_passkey`,
`non_digit_passkey_is_malformed`, `empty_passkey_is_malformed`).

## 3. Таймауты

| Имя | Значение | Что ограничивает |
|---|---|---|
| `SESSION_TIMEOUT` | 90 с | Вся сессия: «застрявший» ресивер не может вечно держать сессию открытой |
| `DISCOVERY_TIMEOUT` | 30 с | Длина окна, записанная в `0xc0`/`0xb2` (секунды). Только значение в регистре: окно закрывает сам ресивер |
| `LOCK_CONFIRMATION_TIMEOUT` | 2 с | Сколько ресивер может молчать после «ОК» на открытие лока, пока не придёт `0x4a` (Solaar — ~1.5 с, три проверки по 500 мс; здесь чуть мягче) |
| `RECEIVER_REGISTER_TIMEOUT` | 10 с | Бюджет ожидания чужой фазы регистров (`host_lock.rs`) |
| `CODENAME_TIMEOUT` | 250 мс | Лимит чтения имени слота (`slots.rs`) |

## 4. Сессия (`run_pairing`)

Конечный автомат `SessionState`:

- `BoltDiscovery` — окно `0xc0` открыто, `PairingEvent::Searching`
  сразу после `ACK` записи;
- `BoltPairing` — после `Pair(DiscoveredDevice)`: `0xc1 [0x01, …]`,
  затем `Passkey` (при `authentication & 0x01` — цифры для
  клавиатуры, иначе 10-битная MSB-последовательность кликов `L/R`,
  `passkey_to_clicks`);
- `UnifyingOpening` — запись `0xb2 [0x01]` принята, но `0x4a`
  «открыт» ещё не пришёл;
- `UnifyingPairing` — `0x4a` с `open = 1` подтверждён.

Флаги: `PAIRING_NOTIFICATIONS = WIRELESS | SOFTWARE_PRESENT`
добавляются к найденному до сессии слову (ресивер стримит
пейринг-события только при обоих); по завершении — **best-effort**
запись слова, прочитанного **до** сессии (инвентарь и стороннее ПО
держат свои биты); ошибка чтения не записывает ничего.

Ловушки фазы, зафиксированные тестами (`pairing/tests.rs`):

- `a_lock_confirmation_that_beat_the_write_ack_still_counts` —
  `0x4a`, пришедший до ответа записи `0xb2 [0x01]` (слушатель
  ставится **до** записи), не теряется;
- `an_unconfirmed_unifying_lock_fails_the_session_and_closes_the_lock` —
  `0x4a` не пришёл за 2 с →
  `Register("the receiver did not open the pairing lock")` +
  `0xb2 [0x02]`;
- `a_refused_unifying_lock_fails_the_session_at_once` —
  `0x4a` с `error != 0` → `PairingError::Device(code)`;
- `queued_discovery_notifications_after_selection_do_not_emit_device_found` —
  `DeviceFound` жёстко привязан к фазе: поздние `0x4f`-кадры не
  «откатывают» сессию из `BoltPairing` в `BoltDiscovery`;
- `unifying_session_rejects_bolt_pair_command_before_writing_it` —
  `Pair(DiscoveredDevice)` в Unifying-сессии отклоняется до записи
  (`UnsupportedCommand`);
- `failed_bolt_pair_write_cancels_bolt_pairing`,
  `malformed_passkey_after_pair_cancels_bolt_pairing` — сбой записи
  или неверный пасс-код отменяет сессию: `cancel` фазокректен
  (`BoltDiscovery → 0xc0 [.., 0x02]`, `BoltPairing → 0xc1 [0x02]`,
  `Unifying* → 0xb2 [0x02, 0, 0]`).

`unpair(backend, route)`: `Bolt`/`Unifying` → `0xc1 [0x03,
slot]` / `0xb2 [0x03, slot, 0]`; `Direct`/`RawHid` →
`ReceiverNotFound`. Слот освобождается: устройство вернётся к этому
хосту только после повторного пейринга.

## 5. Чистый план и симулятор (`pairing/plan.rs`)

`ReceiverPairingPlan` — чистое описание того, что живая сессия
(`run_pairing`) пишет в регистры: семья `ReceiverFamily` плюс
упорядоченные шаги `PlanStep`, по одному шагу на запись в регистр.
План ничего не исполняет — нет устройства, канала, хоста; его роль —
dry-run, тесты и проверка до записи в ресивер.

### 5.1 Модель

- `PlanStep { label: &'static str, request: ReceiverRequest }` — метка
  для человека и запрос. Байты план не хранит: `PlanStep::encode()` и
  `ReceiverPairingPlan::encode()` вызывают тот же
  `ReceiverRequest::encode()` (`pairing::requests`), что используют
  живая сессия и CLI `receiver pair|unpair --dry-run` (раздел 7).
  Один источник байтов — план не может разойтись с тем, что уходит на
  провод (`bolt_pair_plan_encodes_through_the_shared_encoders`).
- `ReceiverPairingPlan { family, steps }`: `new(family)` — пустой план;
  `push(PlanStep)` — шаг в конец; `steps()` / `family()` — чтение;
  `encode()` — `Vec<EncodedRequest>` в порядке записи.

### 5.2 Шаги (конструкторы)

| Конструктор | Шаги (метка → запрос) |
|---|---|
| `bolt_pair(address, authentication, entropy, timeout_seconds)` | `open discovery` → `BoltDiscoveryStart`; `pair device (auto slot)` → `BoltPair`; `close discovery` → `BoltDiscoveryStop` |
| `bolt_discovery(timeout_seconds)` | `open discovery`; `close discovery` — жизненный цикл окна без устройства |
| `bolt_unpair(slot)` | `remove slot` → `BoltUnpair` |
| `unifying_pair(timeout_seconds)` | `open pairing lock` → `UnifyingLockOpen`; `close pairing lock` → `UnifyingLockClose` |
| `unifying_unpair(slot)` | `remove slot` → `UnifyingUnpair` |
| `new(family)` + `push` | произвольный порядок шагов |

`timeout_seconds` — длина окна в секундах; живая сессия берёт
`DISCOVERY_TIMEOUT` (30 с, раздел 3), конструкторы плана принимают
значение аргументом.

### 5.3 Пакеты

Байты каждой записи — те же, что в разделе 1.1 (ширина по пайлоаду:
`Short([u8; 3])` либо `Long([u8; 16])`). Адресация шагов фиксирована
семьёй плана: шаги `bolt_*` пишут только `0xc0`/`0xc1`, шаги
`unifying_*` — только `0xb2` (тесты `*_encode_through_the_shared_encoders`
проверяют и байты, и адреса регистров).

Пример `bolt_pair([de, ad, be, ef, 01, 02], 0x11, 20, 7)` — три шага:

```text
0xc0 short: 07 01 00  - open discovery
0xc1 long: 01 00 de ad be ef 01 02 11 14 00 00 00 00 00 00  - pair device (auto slot)
0xc0 short: 07 02 00  - close discovery
```

`entropy` 20 = `0x14`; `timeout_seconds` 7 = `0x07`.

### 5.4 Проверки (`ReceiverSimulator`)

`ReceiverSimulator::new(family)` — модель ресивера без устройства:
внутри `bolt_window: Option<u8>` (длина открытого окна) и
`unifying_lock_open: bool`. `accept(&ReceiverRequest)` отвечает как
настоящий ресивер:

| Запрос | Условие отказа |
|---|---|
| любой запрос чужой семьи | `SimulatorReject::WrongFamily { request: "Bolt" \| "Unifying" }` — это не `Rejected` |
| `BoltDiscoveryStart` | `the discovery window is already open` (окно уже открыто) |
| `BoltDiscoveryStop` | `no discovery window is open` (окна нет); `the stop closes a different window than the one it opened` (длина стопа != длине старта) |
| `BoltPair` | `the discovery window is not open` (окно не открыто); `the pairing entropy exceeds twenty bits` (entropy > 20) |
| `BoltCancel` | `there is no discovery window to cancel` (окна нет) |
| `BoltUnpair { slot }`, `UnifyingUnpair { slot }` | `the slot is outside the receiver's capacity` (слот вне `1..=MAX_SLOTS`) |
| `UnifyingLockOpen` | `the pairing lock is already open` (лок уже открыт) |
| `UnifyingLockClose` | `the pairing lock is not open` (лок не открыт) |

Успешный `accept` меняет состояние модели: `BoltDiscoveryStart` ставит
окно, `BoltDiscoveryStop`/`BoltCancel` снимают, `UnifyingLockOpen`
открывает лок, `UnifyingLockClose` закрывает.

### 5.5 Реплей (`verify_with`)

`ReceiverPairingPlan::verify_with(&sim)` (он же
`ReceiverSimulator::run(&plan)`) реплеит шаги через модель по
порядку записи. Полный реплей — `Ok(Verification { steps_checked: n })`;
первый отказ останавливает реплей и приносит `PlanError::Rejected
{ step, reason }` или `PlanError::WrongFamily { step, request }` с
нулевым индексом шага (`a_failing_step_stops_the_replay`). Пустой план
— `Ok(Verification { steps_checked: 0 })`.

### 5.6 Границы

- План не заменяет сессию: `run_pairing` пишет в регистры сам и живёт в
  фазовом автомате `SessionState` (раздел 4); план описывает тот же
  поток байтов и проверяется без железа.
- Симулятор не моделирует нотификации (`0x41`/`0x4a`/`0x54`, раздел 2);
  проверка плана не гарантирует, что живой ресивер ответит `0x54` с
  нужным слотом — единственный арбитр по-прежнему живое железо
  (раздел 8).
- `BoltPair` принимается только при открытом окне — то же правило, по
  которому живая сессия пишет `0xc1 [0x01, …]` лишь в фазе
  `BoltPairing`.
- Реэкспорт: `pairing.rs` реэкспортирует типы плана, `lib.rs` —
  повторный реэкспорт (`ReceiverPairingPlan`, `PlanStep`,
  `ReceiverSimulator`, `SimulatorReject`, `PlanError`, `Verification`).

### 5.7 Тесты (`pairing::plan::tests`, 16)

- `bolt_pair_plan_encodes_through_the_shared_encoders` — метки и байты
  трёх шагов; регистры `0xc0`, `0xc1`, `0xc0`;
- `unifying_pair_plan_encodes_through_the_shared_encoders` — два шага,
  все в `0xb2`;
- `bolt_pair_plan_pair_with_auto_slot` — второй шаг несёт `BoltPair`
  с авто-слотом;
- `bolt_pair_plan_verifies_on_the_simulator` — полный реплей,
  `steps_checked: 3`;
- `unifying_pair_plan_verifies_on_the_simulator` — `steps_checked: 2`;
- `bolt_plans_verify_on_the_bolt_simulator` — `bolt_discovery(7)`,
  `bolt_unpair(3)` проходят на Bolt-симуляторе;
- `bolt_plan_on_a_unifying_simulator_is_a_family_mismatch` —
  `PlanError::WrongFamily { step: 0, request: "Bolt" }`;
- `a_unifying_simulator_rejects_bolt_packets` — `WrongFamily`, затем
  успешный `UnifyingLockOpen`;
- `pair_before_the_discovery_window_opens_is_rejected` — пара до окна
  отклоняется;
- `closing_discovery_with_a_different_window_is_rejected` — стоп
  чужой длины отклонён, своей длины — закрывает окно;
- `cancelling_an_open_window_closes_it` — отмена без окна отклонена,
  после старта закрывает окно, новый старт снова принимается;
- `unpair_requires_a_slot_the_receiver_can_address` — `0` и
  `MAX_SLOTS + 1` отклонены, `MAX_SLOTS` принят;
- `entropy_beyond_twenty_bits_is_rejected` — 21 бит отклонены;
- `unifying_lock_open_is_a_pair_once_and_close_needs_it_open` —
  закрытие до открытия и повторный `LockOpen` отклонены;
- `empty_plan_verifies_without_steps` — `steps_checked: 0`;
- `a_failing_step_stops_the_replay` — `BoltPair` первым шагом:
  `PlanError::Rejected { step: 0, reason: "the discovery window is not open" }`.

## 6. Выбор ресивера

`ReceiverSelector` (`gearport-core/src/hid/pairing.rs`): `First`,
`BoltUid(String)`, `ReceiverUid { product_id, uid }`. Явный
`ReceiverUid` не «перепрыгивает» на чужой товар: ошибка открытия
на узле, чья идентичность совпадает с кэшем инвентаря
(`ReceiverIdentityCache`), возвращается как есть; «ресивера нет» —
всегда `ReceiverNotFound`. `list_pairing_receivers` читает `uid`
через `get_unique_id()` **под фазой** (`lock_receiver_registers`,
`RECEIVER_REGISTER_TIMEOUT = 10 с`); чужую фазу не читает.

Фаза регистров держится на всю сессию (`OpenReceiver._registers`):
инвентарь в другие процессы в это время проходит мимо, подхватит
новые пейринг-события после освобождения.

## 7. CLI: `gearport receiver` (`crates/gearport-cli/src/cmd/receiver.rs`)

`slots` — живое чтение `0xB5` (только чтение, под фазой; чужие узлы
пропускаются с пометкой в `stderr`). `pair`/`unpair` — **только**
распечатка байтов: ровно те пайлоады, что выдают
`gearport-device`-энкодеры, и ничего не отправляется.

Без `--dry-run` команда **падает** с объяснением, что живой
пейринг — за агентом:
«`receiver pair` is a dry run: pass --dry-run (the live pairing
session is the agent's)» (тесты `pair_refuses_without_dry_run`,
`pair_and_unpair_parse_without_dry_run_for_the_runtime_refusal`).

Фактический вывод (проверено на рабочем дереве):

```text
$ gearport receiver pair bolt --dry-run --address aa:bb:cc:dd:ee:ff
bolt pair dry-run (nothing sent):
  0xc0 short: 1e 01 00  - open discovery
  0xc1 long: 01 00 aa bb cc dd ee ff 00 0a 00 00 00 00 00 00  - pair device (auto slot)
  0xc1 long: 02 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00  - cancel pairing
  0xc0 short: 1e 02 00  - close discovery

$ gearport receiver unpair bolt --dry-run --slot 2
bolt unpair dry-run (nothing sent):
  0xc1 long: 03 02 00 00 00 00 00 00 00 00 00 00 00 00 00 00  - remove slot

$ gearport receiver pair unifying --dry-run
unifying pair dry-run (nothing sent):
  0xb2 short: 01 00 1e  - open pairing lock
  0xb2 short: 02 00 00  - close pairing lock

$ gearport receiver unpair unifying --dry-run --slot 4
unifying unpair dry-run (nothing sent):
  0xb2 short: 03 04 00  - remove slot
```

Порядок в Bolt-списке — не маршрут успешной сессии, а полный набор
байт, которые сессия может написать (старт/стоп обнаружения,
пейринг и отмена). `unifying` в `bolt`-ветке не нужен: окно
открывается без BTLE-адреса, `--address` у `pair bolt` обязателен
(12 hex-символов, `:` или пробел — по желанию).

Правила парсинга (тесты `pair_and_unpair_*`,
`unpair_refuses_slots_outside_the_registry_capacity`):

- `--family bolt|unifying` обязателен;
- `--slot` в `1..=MAX_SLOTS` (`0` или `>6` → ошибка);
- каждая строка проходит через тот же `request.encode()` —
  печатаются байты **того же** энкодера, что и живой путь, без
  отдельной копии формата.

`--json`-форма (один документ): `{"schema_version": 1, "action",
"family", "dry_run": true, "packets": [{"note", "register",
"width", "payload"}]}` (`PacketJson`, `print_packets`; тест
`packet_projection_renders_register_and_payload`).

`slots`: `capacity` берётся из реестра (`pairing_slots()`:
`Bolt/Unifying = 6`, `Nano/Lightspeed = null`) — «выдуманная»
ёмкость запрещена тестами
`a_lightspeed_receiver_projects_null_capacity_and_its_slots`,
`a_bolt_receiver_projects_the_registry_capacity`; список слотов —
из ответа `0xB5`.

## 8. Ограничения

- **Протокол — реверс-инжиниринг** (Solaar + парсер `0x41` в
  `hidpp 0.1.0`); каждый байт помечен в коде. Единственный арбитр —
  живое железо; для C547 на этой машине живых проверок нет, есть
  кассеты фикстур и чек-лист `docs/specs/g502x-live-checklist.md`.
- **Windows: G HUB держит свои биты** в `0x00`; сессия читает и
  восстанавливает исходное слово, а не пишет значение по умолчанию.
- **Одна сессия на агент:** параллельный `start_pairing` —
  `AlreadyActive`; смена ресивера только после `Cancel`/завершения
  (`docs/PAIRING.md`, `crates/gearport-agent/src/pairing.rs`).
- **`MAX_SLOTS = 6` жёстко:** слот-адрес `0xff` — индекс самого
  ресивера, а не слот устройства; новая команда с `0xff`-слотом —
  ошибка адресации.
- **`Direct`/`RawHid` без ресивера:** `unpair` на них —
  `ReceiverNotFound`.
- **`0x41 { established: false }` и неизвестные `sub_id` молча
  игнорируются** (ветки `match` в `drive`): сессия ждёт дальше, не
 меняя фазу.

## 9. Источники

- `crates/gearport-device/src/pairing/plan.rs` — `ReceiverPairingPlan`,
  `PlanStep`, `ReceiverSimulator`, `SimulatorReject`, `PlanError`,
  `Verification`, `encode`, `verify_with`, тесты плана.
- `crates/gearport-device/src/pairing.rs` — `RECEIVER_INDEX`,
  `SESSION_TIMEOUT`, `DISCOVERY_TIMEOUT`,
  `LOCK_CONFIRMATION_TIMEOUT`, `SessionState`, `run_pairing`,
  `unpair`, `passkey_to_clicks`, `entropy`.
- `crates/gearport-device/src/pairing/requests.rs` —
  `ReceiverRequest`, `RequestPayload`, `EncodedRequest`,
  `slot_read`, `PAIRING_SUB_REGISTER_BASE`, тесты байтов.
- `crates/gearport-device/src/pairing/registers.rs` — `0xb2`,
  `0xc0`, `0xc1`, `PAIRING_NOTIFICATIONS`, `ReceiverFull`.
- `crates/gearport-device/src/pairing/notification.rs` — `0x41`,
  `0x4a`, `0x4d`, `0x4f`, `0x53`, `0x54`, `decode`,
  `parse_notification`, `subscribe`.
- `crates/gearport-device/src/slots.rs` — `MAX_SLOTS`,
  `list_receiver_slots`, `parse_pairing_reply`,
  `parse_bolt_codename`, `parse_unifying_codename`,
  `CODENAME_TIMEOUT`.
- `crates/gearport-device/src/host_lock.rs` —
  `RECEIVER_REGISTER_TIMEOUT`, `ReceiverRegisterPhase`,
  `lock_receiver_registers`.
- `crates/gearport-core/src/hid/pairing.rs` — `ReceiverSelector`,
  `PasskeyMethod`, `Click`, `PairingError`.
- `crates/gearport-hidpp/src/receiver.rs`, `receiver/bolt.rs` —
  `RECEIVER_DEVICE_INDEX`, `NotificationFlags`, `Bolt::Register`
  (`0xb5`, `0xc0`, `0xc1`), `get_unique_id`.
- `crates/gearport-cli/src/cmd/receiver.rs` — `ReceiverCmd`,
  `PacketJson`, `print_packets`, `unpair_packets`, тесты
  ди-рай-путов.
- `crates/gearport-agent/src/pairing.rs` — `ReceiverBusy`,
  `AlreadyActive`.
- `docs/specs/receiver-slots.md`, `docs/PAIRING.md`,
  `docs/specs/g502x-live-checklist.md` — соседние спецификации.