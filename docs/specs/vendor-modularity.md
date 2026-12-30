# Граница вендоров: Logitech и другие (WP0.1)

Дата: 28.12.2026. Ветка: `wave6/w8`. Статус: спека — документ, код не
меняется. Все ссылки вида `путь:строка` по дереву на дату написания.
Парная задача: `docs/reports/72h-C-w8c.md`.

## 0. Область

- Ядро (по `AGENTS.md`): `gearport-core` (адресация, конфиг),
  `gearport-ipc` (контракт процессов), `gearport-agent-core`
  (оркестрация), `gearport-desktop`, `gearport-overlay` (представление).
- Вендор-зависимость в этом репозитории - три вида: USB-идентичность
  (VID/PID), имя-метка ("Logi", "Logitech" в строках) и протокол
  (Logitech HID++, бренды приёмников Bolt/Unifying/Nano/Lightspeed).
- Цель WP0.1: зафиксировать, где вендор-зависимость живёт сейчас, и
  каким путём новый вендор подключается без правки `gearport-core`
  и `gearport-ipc`.

## 1. Карта владения фактами

| Факт | Путь:строка |
|---|---|
| `LOGITECH_VENDOR_ID: u16 = 0x046d` — единственный источник истины | `crates/gearport-device-registry/src/lib.rs:22` |
| Реэкспорт `LOGITECH_VENDOR_ID` в `core` | `crates/gearport-core/src/hid/route.rs:22` |
| Реэкспорт `LOGITECH_VENDOR_ID` (в виде `LOGITECH_VID`) | `crates/gearport-camera/src/lib.rs:259` |
| Реэкспорт `LOGITECH_VENDOR_ID: u32` для хука (расширенный тип) | `crates/gearport-hook/src/lib.rs:54` |
| Дубль `LOGITECH_VENDOR_ID: u16` в крейте форка | `crates/gearport-legacy/src/lib.rs:40` |
| `DeviceRoute`: `Bolt{receiver_uid, slot}`, `Unifying{...}`, `Direct{vendor_id, product_id}`, `RawHid{vendor_id, product_id, usage_page, usage_id, identity}` | `crates/gearport-core/src/hid/route.rs:42` |
| Выборка приёмника строго по Logitech VID: `find_receiver(LOGITECH_VENDOR_ID, product_id)` | `crates/gearport-core/src/hid/route.rs:92,100,108` |
| Реестр приёмников `RECEIVERS`, `ReceiverBrand`, `ReceiverProtocol`, слоты 6+6 | `crates/gearport-device-registry/src/receiver.rs:6-79` |
| Граница «открыть канал»: `open_route_channel`, `receiver::detect` | `crates/gearport-device/src/channel/route.rs:44,70,86` |
| Протокольный детект `Bolt`/`Unifying` — жёсткий форк `hidpp` | `crates/gearport-hidpp/AGENTS.md`, `crates/gearport-hidpp/src/receiver.rs:96` |
| Фильтр «наш» в HID-списке: `node.vendor_id == LOGITECH_VENDOR_ID` | `crates/gearport-device/src/inventory/hid_only.rs:58` |
| Выборка/предикат транспорта по `0x046d` | `crates/gearport-hid/src/transport.rs:355,396`; `transport/hotplug.rs:40,59` |
| Тестовая «чужая» сторона: `APPLE: u16 = 0x05ac` | `crates/gearport-hid/src/transport/hotplug.rs:77` |
| Тест «чужой вендор отброшен» (Keychron `0x3434`) | `crates/gearport-device/src/inventory/hid_only.rs:129` |
| Метка `EventDevice::is_logitech`: либо VID, либо строка (`logitech` в имени, префикс `logi `) | `crates/gearport-hook/src/lib.rs:98` |
| Linux-путь хука: `vendor_id != LOGITECH_VENDOR_ID` | `crates/gearport-hook/src/linux.rs:241` |
| Фильтр в `pairing` по `find_receiver(0x046d, …)` | `crates/gearport-device/src/pairing.rs:147,351` |
| Фильтр в десктоп-состоянии (снимок наблюдений) по `0x046d` | `crates/gearport-desktop/src/state/devices.rs:245` |
| CLI: отбор по `gearport_hid::LOGITECH_VENDOR_ID` | `crates/gearport-cli/src/cmd/list.rs:232`, `cmd/devices.rs:308` |
| В контракте `gearport-ipc` слова `Vendor` нет нигде | проверено: `git grep -n "Vendor" -- crates/gearport-ipc/src` — пусто |

Кроме `device-registry`, реестр хранит и прикладные описания: `g600.rs`,
`litra.rs`, `headset.rs`, `keypad.rs`, `camera.rs` — автономные
устройства описаны по (`vendor_id`, `usage`) и живут в
`gearport-device/src/inventory/standalone.rs:33` (`standalone_device`).

## 2. Что считается вендор-фактом

1. USB-идентичность: `VID`/`PID` — на входе транспорта и в маршрутах
   (`Direct`, `RawHid`).
2. Протокол: только Logitech (`hidpp` — жёсткий форк по `AGENTS.md`);
   `ReceiverBrand` — витрина, не срез ветвления.
3. Имя-метка: `is_logitech()` читает строку имени — самый хрупкий
   факт, и он здесь единственный текстовый.

Всё остальное в `core`/`ipc`/`agent-core`/UI от вендора не зависит:
`DeviceRoute::Direct{vendor_id, product_id}` и `RawHid{...}` несут
вендорную пару как данные, а не как ветвление.

## 3. Как подключается новый вендор без правки ядра

Формально ядро (`gearport-core`, `gearport-ipc`, `gearport-agent-core`)
адресует устройство по вендор-паре как по данным, поэтому подключение
нового вендора сводится к четырём точкам, все — вне ядра:

1. `gearport-device-registry`: свой модуль идентичности (по образцу
   `receiver.rs` / `g600.rs` / `litra.rs`): `VID`, `PID`, свои
   автономные описания по `usage`.
2. `gearport-hid`: транспортная ветка под этот `VID` (по образцу
   `transport.rs`/`hotplug.rs` для Logitech и `0x05ac` для Apple).
3. `gearport-hook`: свой `Vendor`-параметр вместо `LOGITECH_VENDOR_ID`
   в `is_logitech`-логике (сейчас это `0x046d` + строка `logi`).
4. Кэш/агент: `cache`/`ledger` хранят (`vendor_id`, `product_id`) как
   есть; маршрутизация по `DeviceRoute::Direct`/`RawHid` не требует
   новых ветвей.

Что НЕ требуется: правка `gearport-core` (новые ветки маршрута не
нужны) и `gearport-ipc` (в контракте нет вендорного типа — ни одну
сторону там не ветвим; данные едут как `VID`/`PID` в `DeviceRoute`).

Чего сегодня нет (и это фиксируем как факт, не как план): в
`AGENTS.md`/репозитории нет трейта `Vendor`, единого `VendorId` или
реестра для сторонних вендоров (нет `enum Vendor { Logitech, … }`),
и `is_logitech()` - единственный текстовый определяющий признак.

## 4. Риски

1. Дубли `LOGITECH_VENDOR_ID`: минимум три объявления
   (`device-registry:22`, `gearport-legacy:40`, `hook:54`), поэтому
   риск рассинхрона; выше по `AGENTS.md` («одно решение — один
   владелец») путь один — перенос в `device-registry`, направление
   для отдельной волны.
2. Метка `is_logitech` по `product_name` (`logi`-префикс) — строка
   нестабильна; чужие устройства между строк проходят.
3. Жёсткий `0x046d` в нетестовых фильтрах: `hid_only.rs:58`,
   `transport.rs:355,396`, `hotplug.rs:40,59`, `pairing.rs:147`,
   `desktop/devices.rs:245`, `cli/list.rs:232` — при подключении
   чужого эти места не трогать нельзя; они и есть точка расширения
   на уровне транспорта.
4. Тесты фиксируют «Logi-центричность» (`hid_only.rs:129` — чужой
   Keychron `0x3434` отброшен): это контракт на сегодня, а не на
   завтра — его не следует ломать без новой задачи.
5. `0x046d` в `crates/**/*.rs` встречается в 119 файлах, и часть
   `0x046d` — данные тестов/фикстур; смоделировать «второе
   вендорное поведение» только в тестах недостаточно, нужен
   транспортный уровень.
6. Форк `gearport-*`: `gearport-legacy` держит свой
   `LOGITECH_VENDOR_ID` — рассинхрон с `device-registry` разрешим
   только переносом, не копированием.
7. `gearport-hid` уже несёт «чужой» VID в ферменте
   (`APPLE: u16 = 0x05ac` в `transport/hotplug.rs:77`, тест
   `arrived(1, Some([LOGITECH_VENDOR_ID, APPLE]))`), но Windows-ветка
   идёт через composite-канал (`transport/windows.rs`): при
   подключении нового вендора расширять нужно эту ветку, а не
   заводить новую.

## 5. Вне спеки

- Реализация «второго» вендора (какой конкретно) — тема WP8+.
- Любая правка `gearport-ipc` — запрещена по п. 2 (вендорного типа в
  контракте нет; данные `VID`/`PID` едут через `DeviceRoute`).
- Зона `DeviceKind`/`kind` — на неё действуют отдельные правила
  `AGENTS.md` (только идентичность, не справочник действия); WP0.1 их
  не трогает.

## 6. Источники (только чтение)

- `git grep -n "LOGITECH_VENDOR_ID" -- crates` (все объявления/флаги).
- `git grep -n "0x046d" -- "crates/**/*.rs"` (119 файлов).
- `git grep -n "Vendor" -- crates/gearport-ipc/src` — пусто.
- `sed -n` по `receiver.rs`, `route.rs`, `lib.rs` (`hook`),
  `transport.rs`, `hotplug.rs`, `standalone.rs`, `hid_only.rs`,
  `pairing.rs`, `devices.rs` (фр. 40-146).
- `AGENTS.md` (`gearport-device`), `gearport-hidpp/AGENTS.md`.
