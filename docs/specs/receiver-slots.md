# Слоты ресиверов: модель, команды, риски, состав

Дата: 28.12.2026. Ветка: `wave9/w6`, worktree `D:\work\gearport-wt\w6`.
Статус: спецификация; код не менялся.

Замечание к постановке: крейта `gearport-receiver` в репозитории нет
(см. `Cargo.toml`: членов воркспейса такой нет). Логика ресиверов
распределена по четырём местам:

| Место | Ответственность |
|---|---|
| `crates/gearport-device-registry/src/receiver.rs` | идентичности ресиверов: USB VID/PID, бренд, протокол, число слотов |
| `crates/gearport-core/src/hid/route.rs` | адресация: `DeviceRoute` (ресивер + слот, прямой, raw) |
| `crates/gearport-device/src/pairing/` (+ `pairing.rs`) | сессии пейринга, команды, выбор ресивера, фазы регистров |
| `crates/gearport-hidpp/src/receiver/` (либ-имя `hidpp::receiver`) | протокольный слой: `Bolt`, `Unifying`, `NotificationFlags` |

`046d:c547` - Lightspeed-ресивер (реестр), проверен на этом ПК с G502
X (слот 1; см. ниже и `docs/reports/72h-C-w6e.md`).

## 1. Термины

- **Ресивер** - USB-донгл `046d` (`LOGITECH_VENDOR_ID = 0x046d`),
  через который достигаются спаренные устройства. Две независимые
  оси: `ReceiverBrand` (маркетинг: `Bolt`, `Unifying`, `Nano`,
  `Lightspeed`) и `ReceiverProtocol` (провод: только `Bolt` и
  `Unifying`). Все не-Bolt бренды (Nano, Lightspeed) говорят по
  `Unifying`-протоколу.
- **Слот (pairing slot)** - адрес устройства внутри ресивера, поле
  `slot` рядом с `receiver_uid` в маршруте. У `Direct`-маршрута слота
  нет: адрес - `DIRECT_DEVICE_INDEX = 0xff` (self-index). Слот в
  Bolt/Unifying - 1..=6.
- **Фаза регистров** (`ReceiverRegisterPhase`, `host_lock.rs`) -
  межпроцессная блокировка на регистры ресивера. Ответы HID++ 1.0 не
  несут software id: без блокировки два процесса принимают ответы
  друг друга за свои.

## 2. Реестр (`crates/gearport-device-registry/src/receiver.rs`)

14 записей `RECEIVERS`; 30 тестов крейта, зелёные на 28.12.2026:

| PID | Бренд | Протокол | Подтверждение |
|---|---|---|---|
| `0xc52b`, `0xc532` | Unifying | Unifying | реестр |
| `0xc51a` | Nano | Unifying | Solaar `NANO_RECEIVER_C51A` (MX Revolution) |
| `0xc534` | Nano | Unifying | Solaar `NANO_RECEIVER_C534` (MK270/MK295) |
| `0xc537` | Nano | Unifying | комплект G602 |
| `0xc53e` | Nano | Unifying | Spotlight (WPID `0x405c`) |
| `0xc539` | Lightspeed | Unifying | G502, G Pro Wireless, G604 |
| `0xc53a` | Lightspeed | Unifying | POWERPLAY |
| `0xc53d` | Lightspeed | Unifying | Solaar `LIGHTSPEED_RECEIVER_C53D` (G613, WPID `0x4065`) |
| `0xc53f` | Lightspeed | Unifying | G305 (WPID `0x4074`) |
| `0xc541` | Lightspeed | Unifying | G915 (WPID `0x407c`) |
| `0xc547` | Lightspeed | Unifying | G915 (WPID `0x407c`), G502 X |
| `0xc548` | Bolt | Bolt | реестр |
| `0xc54d` | Lightspeed | Unifying | PRO X SUPERLIGHT 2 DEX (WPID `0x40b8`) |

Функции:

- `find_receiver(vendor, product) -> Option<&'static ReceiverDescriptor>`
  - точный поиск по USB-идентичности.
- `ReceiverDescriptor::pairing_slots() -> Option<u8>` - `Bolt`/
  `Unifying` = `Some(6)`; `Nano`/`Lightspeed` = `None`. `None`
  намеренно: количество зависит от модели. Тест
  `pairing_slots_are_recorded_only_where_the_family_fixes_them`.
- Правило файла (комментарий): каждая запись обязана быть
  подкреплена верификацией на железе или авторитетной реализацией
  (основной источник - Solaar).

## 3. Модель слотов (адресация)

`crates/gearport-core/src/hid/route.rs`:

- `DeviceRoute` - четыре режима:
  - `Bolt { receiver_uid, slot }` - канал ресивера + слот;
    `receiver_uid` - уникальный ID (у Bolt - unique ID, у
    Unifying - серийник).
  - `Unifying { receiver_uid, slot }` - то же, ресивер говорит по
    HID++ 1.0.
  - `Direct { vendor_id, product_id }` - прямой USB/Bluetooth,
    адрес `0xff`.
  - `RawHid { vendor_id, product_id, usage_page, usage_id,
    identity }` - standalone (Litra); никогда не идёт в HID++-код,
    ищется `find_raw_route_node`.
- `DeviceRoute::device_index()` - для `Bolt`/`Unifying` сам `slot`,
  для `Direct`/`RawHid` - `0xff`.
- `DeviceRoute::for_slot(&DeviceInventory, slot) -> Option<Self>` -
  построение маршрута из инвентаря: есть `unique_id` и протокол
  `Unifying` - `Unifying`; есть `unique_id`, протокол не `Bolt` -
  `Bolt` + `debug!`«unknown receiver PID - routing as Bolt» (решение:
  неизвестный PXM не молча отбрасывать); `unique_id` нет и
  `slot == 0xff` - `Direct`; `unique_id` нет, слот не `0xff` -
  `None` (запись пропускается, а не уходит в пустой адрес).
- `shares_transport()` - сравнение `receiver_uid` (для `Direct`
  идентичность не доказать - `false`).
- `receiver_display_name()` - "Logi Bolt Receiver" / "Nano Receiver" /
  "Lightspeed Receiver" / "Unifying Receiver"; тест
  `receiver_families_have_their_own_display_names` запрещает
  выдавать Lightspeed/Nano за Unifying.
- `DeviceRoute` - wire-тип (каждый per-device RPC): порядок
  вариантов и полей - протокол, изменения требуют `PROTOCOL_VERSION`
  (`crates/gearport-ipc/AGENTS.md`).

Инвентарь (`crates/gearport-device/src/inventory.rs`):

- `DeviceInventory { receiver: ReceiverInfo, paired: Vec<PairedDevice> }`;
  `ReceiverInfo { name, vendor_id, product_id, unique_id }`.
- `PairedDevice { slot, codename, wpid, kind, online, battery,
  model_info, capabilities, settings_revision, hidpp10 }`; `slot` -
  «1..=6 для Bolt», `wpid` - `None` для офлайн-устройств.
- Два источника на инвентарь (комментарий в `inventory.rs`):
  `trigger_device_arrival`-события (дают `wpid` только для
  онлайн-устройств) + `get_device_pairing_information`, опрашиваемый
  по каждому слоту (покрывает спящие и чужие-хостовые слоты, но без
  `wpid`); слияние - чтобы «спящая MX» имела кодовое имя и тип.
- Bolt под одним USB-узлом публикует все 6 слотов
  (`channel/registry.rs`: «a Bolt publishes all six slots under one
  node»); два слота одного ресивера делят один физический канал
  (`SharedChannel`; тест
  `one_node_can_publish_multiple_receiver_slots`).
- `routes_for_inventories` строит маршруты только для `online`
  пар (`filter(|paired| paired.online)`).

## 4. Команды

`crates/gearport-device/src/pairing.rs`, `pairing/registers.rs`,
`pairing/notification.rs`. HID++ 1.0; `RECEIVER_INDEX = 0xff` -
адрес самого ресивера. Реверс-инжиниринг по Solaar + `hidpp 0.1.0`
`0x41`-парсер; `hidpp 0.1.0` умеет только читать существующие
пары, `BoltReceiver` закрыт для расширения - поэтому регистры
пишутся напрямую.

### 4.1 Регистры

| Адрес | Имя | Пейлоад |
|---|---|---|
| `0xb2` | `UNIFYING_PAIRING` (короткий) | `[0x01, 0x00, timeout]` - открыть лок; `[0x02, 0x00, 0x00]` - закрыть; `[0x03, slot, 0x00]` - снять слот |
| `0xc0` | `BOLT_DISCOVERY` (короткий) | `[timeout, 0x01, 0x00]` - старт обнаружения; `[timeout, 0x02, 0x00]` - отмена |
| `0xc1` | `BOLT_PAIRING` (длинный, 16 байт) | `[0x01, 0x00, address[6], authentication, entropy]` - пейринг, слот авто-назначается (`0x00`); `[0x02, ...]` - отмена; `[0x03, slot, ...]` - снять слот |

- `PAIRING_NOTIFICATIONS = WIRELESS | SOFTWARE_PRESENT` - на время
  сессии к найденному слову добавляются оба бита; после -
  best-effort-возврат исходного слова (инвентарь и стороннее ПО
  держат свои биты).
- `ErrorType::TooManyDevices` -> `PairingError::ReceiverFull`
  (тест `a_full_receiver_is_its_own_failure`).

### 4.2 Нотификации (`pairing/notification.rs`)

Декод: `payload[0]` - адрес, `payload[k]` = Solaar `data[k-1]`,
короткий фрейм дополняется нулями до 17 байт.

| ID | Имя | Смысл |
|---|---|---|
| `0x41` | DEVICE_CONNECTION | `slot` = `device_index`; `established = (p[1] & 0x20) == 0` |
| `0x4a` | UNIFYING_LOCK | `open = p[0] & 1`, `error = p[1]` |
| `0x4d` | PASSKEY_REQUEST | 6 цифр, NUL-дополненные; не-ASCII -> `MalformedPasskey` (сессия падает - показать неверную аутентификацию нельзя) |
| `0x4f` | DEVICE_DISCOVERY | `p[2]==0` - кадр адреса (`counter = p[0] | p[1]<<8`, `kind = p[4]`, `address = p[7..13]`, `authentication = p[15]`); `p[2]==1` - кадр имени (`len = p[3]`, `name = p[4..]`) |
| `0x53` | DISCOVERY_STATUS | `p[1] != 0` -> ошибка |
| `0x54` | PAIRING_STATUS | `p[1] != 0` -> ошибка; `p[0]==0x02` -> `PairingSucceeded`, слот = `p[8]` |

### 4.3 Сессия (`run_pairing`)

Таймауты: `SESSION_TIMEOUT = 90 s`, `DISCOVERY_TIMEOUT = 30 s`,
`LOCK_CONFIRMATION_TIMEOUT = 2 s`.

- Bolt: `[0xc0 0x01]` (открыт, `PairingEvent::Searching`) ->
  `0x4f`-кадры (адрес + имя собираются в `PartialDevice`, ровно
  один `DiscoveredDevice` на счётчик) -> `Pair(DiscoveredDevice)`
  (`0xc1 0x01`, энтропия: клавиатура 20 бит, остальное 10) ->
  при необходимости `Passkey` (цифры для клавиатуры; для указателя -
  10-битная MSB-последовательность кликов `L/R`) -> `0x54 0x02` ->
  `Paired { slot }`.
- Unifying: `0xb2 [0x01]` -> `0x4a` открыт (иначе
  `Register("the receiver did not open the pairing lock")`) ->
  устройство подключается само -> `0x41` с `established` ->
  `Paired { slot }`.
- Отмена фазокректна (`cancel`): `BoltDiscovery` -> `0xc0 [..,
  0x02]`; `BoltPairing` -> `0xc1 [0x02]`; `Unifying*` -> `0xb2
  [0x02, 0, 0]`.
- `unpair(backend, route)`: `Bolt`/`Unifying` -> `0xc1 [0x03, slot]`
  / `0xb2 [0x03, slot, 0]`; `Direct`/`RawHid` -> `ReceiverNotFound`.
  Слот освобождается: устройство вернётся к этому хосту только
  после повторного пейринга.
- Выбор ресивера: `ReceiverSelector::First`, `BoltUid(String)`,
  `ReceiverUid { product_id, uid }` (`gearport-core/src/hid/
  pairing.rs`). Явный `ReceiverUid` - ошибка открытия не
  маскируется переходом на другой товар (сначала сверка
  инвентарных идентичностей, иначе `warn!` + `continue`);
  «ресивера нет» - всегда `ReceiverNotFound`.
- `list_pairing_receivers(backend)` - `enumerate_hidpp` ->
  `family_for(product_id)` -> `uid` через `get_unique_id()` под
  фазой; в чужую фазу не читает.
- `OpenReceiver` держит `ReceiverRegisterPhase` на всю сессию
  (`RECEIVER_REGISTER_TIMEOUT = 10 s`): инвентарь в другие процессы
  в это время проходит мимо (`open_route_channel` - «чужая фаза -
  мимо», `debug!` + `continue`).

### 4.4 Слои поверх

- Агент (`crates/gearport-agent/src/pairing.rs`): `start_pairing`,
  `pair_device`, `cancel_pairing`, `next_pairing` (long-poll,
  длится до `OBSERVE_HOLD`), `unpair`; одна сессия на агент
  (`AlreadyActive`); ожидание освобождения ресивера - `ReceiverBusy`.
- IPC (`crates/gearport-ipc/src/ipc.rs`): `PairingPhase`
  (`Searching`, `Found(Vec<FoundDevice>)`, `Pairing`, `Passkey`,
  `Paired { slot }`, `Failed(PairingFailure)`), `PairingUpdate`,
  `PairingFailure` (`Hid`, `ReceiverNotFound`, `Register`,
  `Timeout`, `Device`, `Cancelled`, `ReceiverBusy`,
  `WatcherUnavailable`, `ReceiverAccessUnavailable`, `AlreadyActive`,
  `UnknownDevice`, `NoActiveSession`; `AgentRestarted` - историче-
  ский, больше не порождается).
- GUI `Settings -> Receivers` (коммит `56d986f8`):
  `ReceiverSlots { brand, name, capacity: Option<u8>, slots:
  Vec<ReceiverSlot> }`, `SlotOccupant { Empty, Device { record_key,
  reported_name, online }, OldPairing { ... } }`. «Старый
  пейринг» (остаток, слитый в карточку устройства) удаляется со
  своей строки (`unpair_device`). `capacity == None` -> на
  странице только занятые слоты.
- CLI (`crates/gearport-cli/src/cmd/list.rs`): `gearport list`
  печатает «slot N (dot) codename (kind, wpid, battery)» на каждый
  `PairedDevice`; пустые слоты не печатаются.

## 5. C547 - текущая машина

- `046d:c547` в `RECEIVERS`: `Lightspeed` + `Unifying`-протокол;
  комментарий реестра - «verified with a G915 (WPID `0x407c`) and
  G502 X».
- Этот ПК (`docs/reports/72h-C-w6e.md`): `USB\VID_046D&PID_C547`
  «LIGHTSPEED Receiver», `Status OK`; в паре G502 X LIGHTSPEED
  (`046d:409f`), слот 1, батарея 69 %/good (кассета
  `g502-x-lightspeed-001`). На момент замера мышь спала:
  `gearport list` показывал `slot 1 (офлайн) G502 X LS (mouse,
  wpid=409f, battery=--)`; живые `diag *` - «no online HID++
  device found».
- Linux-sysfs подтверждает «дочка под ресивер»:
  `0003:046D:C547.0003/0003:046D:407C.0004` (`crates/gearport-hid/
  src/transport/tests.rs`, `LIGHTSPEED_CHILD`; G915 на `c547`).
- `pairing_slots()` для `0xc547` = `None`: сколько слотов ещё
  свободно, реестр не знает.

## 6. Чего не хватает (кандидаты)

1. **Ёмкость слотов для Nano/Lightspeed.** `pairing_slots() = None`
   намеренно. Если нужна карта «сколько слотов всего» - вариант:
   пер-пID-`slots: Option<u8>` в `RECEIVERS` с подтверждением
   (железо/Solaar), не «магическая 6» в UI.
2. **Сводка слотов в CLI.** Пустой слот виден только в
   `Settings -> Receivers`; в `gearport list` печатаются только
   спаренные устройства. Кандидат: флаг вроде `--all-slots`.
3. **Терминология «слот».** У `Direct`/`RawHid`
   `device_index() = 0xff` - корректно, но в отчётах «слот» и
   «адрес 0xff» регулярно путают; эта спека - первый шаг.
4. **Ключ `config.toml`.** Формат `receiver:{uid}:slot:{n}`
   (`crates/gearport-core/src/config/device.rs`,
   `docs/CONFIGURATION.md`); `receiver:`-ключи не переименовываются
   загрузочной миграцией (`config/identity.rs`). Смена
   `receiver_uid` (другой порт/ресивер/ОС) оставляет настройки в
   старом ключе.
5. **Авто-проверка «живого» C547.** Есть кассета-фикстуры и
   чек-лист (`docs/specs/g502x-live-checklist.md`); авто-тестов
   реального C547 нет. Подтверждение пейринга/открепления слота через
   C547 требует машины с мышью и закрытым G HUB.

## 7. Риски

- **Реестр - отказ по протоколу.** Запись `RECEIVERS` без
  подтверждения = тихий промах `family_for` и неверная
  маршрутизация. Расширение - только с источником (железо или
  Solaar).
- **«Неизвестный PXM -> Bolt» в `for_slot`.** Намеренное поведение
  (не молча терять записи), но любой новый PXM без реестра получит
  `Bolt`-регистрацию; если он на самом деле `Unifying`, ошибку
  найдёт только сессия (`UnsupportedCommand`).
- **`0xff` - только «я ресивер».** Слот `0xff` в пейринг-адресах
  не документирован; новая команда со `0xff`-слотом - ошибка
  адресации.
- **Wire-формат.** `DeviceRoute`, `PairingUpdate`,
  `ReceiverSelector` - только append; `PROTOCOL_VERSION` поднимается при
  изменении поля; два dev-билда одной версии могут разойтись, пока
  `master` не двигает версию (`crates/gearport-ipc/AGENTS.md`).
- **Гонка за регистры.** Без `ReceiverRegisterPhase` два процесса
  ловят чужие ответы (`host_lock.rs`: один спящий слот
  превращается в «нечитаемый», оба инвентаря падают, канал уносят в
  отставку). Если каталог блокировок недоступен - фаза идёт без
  блокировки (отдельный, документированный риск).
- **Протокольные факты - не из спеки Logitech.** Все смещения
  (`0xb2`, `0xc0`, `0xc1`, `0x41`, `0x4a`, `0x4d`, `0x4f`, `0x53`,
  `0x54`) реверс-инжинирены по Solaar и помечены в коде;
  единственный арбитр - живое железо. На Windows G HUB в
  конфликте: в этой сессии `lghub_agent` запущен.
- **Одна сессия на агент.** Параллельный `start_pairing` -
  `AlreadyActive`; смена ресивера - только после отмены/завершения
  текущей сессии (`docs/PAIRING.md`).

## 8. Источники

- `crates/gearport-device-registry/src/receiver.rs` - `RECEIVERS`,
  `pairing_slots()`, `find_receiver()`, тесты.
- `crates/gearport-core/src/hid/route.rs` - `DeviceRoute`,
  `device_index`, `for_slot`, `receiver_display_name`,
  `shares_transport`, тесты.
- `crates/gearport-core/src/hid/pairing.rs` - `ReceiverSelector`,
  `PasskeyMethod`, `PairingError`, `Click`.
- `crates/gearport-core/src/device.rs` - `ReceiverInfo`,
  `PairedDevice` (`slot` 1..=6, `wpid`, `online`,
  `settings_revision`, `hidpp10`).
- `crates/gearport-device/src/pairing.rs` - `run_pairing`,
  `pair_bolt_device`, `unpair`, `RECEIVER_INDEX`, таймауты.
- `crates/gearport-device/src/pairing/registers.rs` - `0xb2`,
  `0xc0`, `0xc1`, `PAIRING_NOTIFICATIONS`, `ReceiverFull`.
- `crates/gearport-device/src/pairing/notification.rs` -
  `0x41`, `0x4a`, `0x4d`, `0x4f`, `0x53`, `0x54`, форматы кадров.
- `crates/gearport-hidpp/src/receiver/` - `Bolt`/`Unifying`,
  `get_device_pairing_information`, `0x50 + (device_index & 0x0f)`.
- `crates/gearport-device/src/channel/route.rs` -
  `open_route_channel`, «чужая фаза - мимо».
- `crates/gearport-device/src/host_lock.rs` -
  `RECEIVER_REGISTER_TIMEOUT = 10 s`, `ReceiverRegisterPhase`.
- `crates/gearport-agent/src/pairing.rs` - `start_pairing`,
  `unpair`, `AlreadyActive`, `ReceiverBusy`.
- `crates/gearport-ipc/src/ipc.rs` - `PairingPhase`, `PairingUpdate`,
  `PairingFailure`, `OBSERVE_HOLD`, `next_pairing`, `unpair_device`.
- `crates/gearport-desktop/src/state/receivers.rs`,
  `crates/gearport-desktop/src/windows/settings/receivers.rs` -
  `ReceiverSlots`, `SlotOccupant`, `OldPairing`.
- `crates/gearport-hid/src/transport/tests.rs` - `LIGHTSPEED_CHILD`
  (`046d:c547` -> `046d:407c`).
- `docs/PAIRING.md`, `docs/specs/g502x-live-checklist.md`,
  `docs/reports/72h-C-w6e.md` - поведение C547 на этой машине.