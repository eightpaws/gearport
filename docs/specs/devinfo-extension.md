# Расширенный инспектор устройств: `devinfo-extension`

WP2 (72-часовой план, волна 10). Статус: **спецификация**; код не
менялся, сборка/тесты не выполнялись (документ).

Владелец формы, обложки, приватности и кодов ошибок -
`docs/specs/devinfo-contract.md` (далее «контракт»): `schema_version`,
`ok`/`data`, `inventory`, `SerialPolicy` (§4), `ApiError` (§5),
`firmware: null` (§7). Этот файл - **расширение** контракта: новые
поля в строке `data.devices[]` (объект `details`) и новые объекты
`data`, аддитивно, без ломающих правок.

Материальная основа (все пути проверены в этом дереве, 28.12.2026):

- `crates/gearport-cli/src/cmd/devices.rs` - строка `DeviceRow`
  (`category`, `kind`, `vid`, `pid`, `product`, `serial`, `transport`,
  `driver`, `battery`, `firmware`, `features_count`), `SerialPolicy`,
  `mask_serial`, `receiver_brand`, `capability_count`, порядок
  `device_rows`; обложка `schema_version|source|count|
  private_suppressed|devices`;
- `crates/gearport-core/src/device.rs` - `DeviceKind`, `Capabilities`,
  `BatteryInfo` (`percentage`/`level`/`status`, `attention()`),
  `DeviceModelInfo` (0x0003: `entity_count`, `serial_number`,
  `unit_id`, `transports`, `model_ids`, `extended_model_id`),
  `ReceiverInfo`, `PairedDevice`, `StandaloneDevice`,
  `DeviceTransports`, `DeviceInventory`;
- `crates/gearport-hidpp/src/feature/` - `device_information` (0x0003
  `getFwInfo`: `DeviceEntityFirmwareInfo`), `battery_status` (0x1000),
  `battery_voltage` (0x1001), `unified_battery` (0x1004),
  `hosts_info` (0x1815), `change_host` (0x1814),
  `wireless_device_status`, `sidetone` (0x8300), `equalizer` (0x8310);
- `crates/gearport-core/src/hid/easy_switch.rs` - `EasySwitchHosts`,
  `EasySwitchSlot`, `HostConnection`, `HostOsKind`;
- `crates/gearport-device-registry/src/` - `receiver` (бренды,
  слоты, 14 записей), `headset` (`G735`,
  `GAMING_HEADSET_DRIVER_ID = "logitech-gaming-headset"`),
  `camera`, `g600`, `litra`, `keypad`;
- `crates/gearport-camera/src/` - `Camera` (`Serialize`),
  `CameraControl` (15), `ControlRange`, `AutoState`, `UsbLink`/
  `UsbSpeed`, `StreamMode(s)`, `CameraAuthorization`;
- `crates/gearport-ipc/src/ipc.rs` - `AgentSnapshot`
  (`status`, `inventory`, `standalone`, `camera_active`, `pairing`,
  `config_revision`), `AgentStatus` (`inventory: InventoryHealth`);
- `fixtures/devices/g502-x-lightspeed-001/profile.json` (WP1) -
  источник примеров; `fixtures/raw-hid/g710-001/` - сырые записи
  G710+ (`gearport-legacy`, 046d:c24d);
- `docs/reports/devinfo-live.md` - фактический вывод `devices --json`
  на этом ПК (28.12.2026): 3 устройства (приёмник C547, G502 X, C310),
  `source: direct`, `count: 3`, `private_suppressed: true`.

Имя бина в коде - `gearport`; `gearport` - целевое имя волны (контракт,
преамбула; переименование не начато).

## 1. Границы расширения

Базовая строка `data.devices[]` - текущая `device_rows`
(`devices.rs`) + целевая форма v1 контракта (§3). Расширение
вводит **не заменой**, а добавкой:

- `data.devices[].details` - объект или `null`; новых верхнеуровневых
  ключей `data` расширение не вводит - целевая форма `data`
  (`inventory.{health,revision,device_count}` + `devices[]`) остаётся
  в контракте §2.

Правила (наследуются из контракта):

1. Обложка, `schema_version: 1`, `ok`, `error.code` - как в контракте
   (§1, §5); новые коды не вводить;
2. Приватность - как в контракте (§4) и `SerialPolicy`:
   `serial`/`unit_id`/`unique_id` - `null` по умолчанию,
   `--include-private` - значение, `--redact-serial` - `<redacted>`;
   `private_suppressed` - на всю строку и на `details`;
3. Всё, что не прочитано с железа/из фикстуры, - `null`, не догадка;
4. Новая информация - только из `gearport-hidpp` (фичи) или
   `gearport-device-registry` (реестр); в `AgentSnapshot` не
   добавлять без волны «Инспектор» (см. §12).

## 2. Прошивка (`firmware`)

Сейчас (контракт §7): `firmware: null` - всегда; 0x0130 в форке
`gearport-hidpp` нет. Реальный источник - **0x0003, функция 1
`getFwInfo`** (`DeviceEntityFirmwareInfo` в `gearport-hidpp`):
на каждую сущность (`entity_count` предел) - 3-буквенный префикс
имени, `number`, `revision`, `build` (4-значное поле: BCD или
бинарное, потолок 9999), `active`, сырые 7 байт
`transportSpecific` (`transport_pid` - только у активной главной
сущности, 0x0003 v1).

Форма (заготовка, волна «Инспектор»):

```json
"firmware": {
  "source": "0x0003",
  "entities": [
    { "entity": "main", "name": "RQ1.14.5", "build": 1220, "active": true },
    { "entity": "bootloader", "name": null, "build": null, "active": false }
  ]
}
```

| Поле | Тип | Источник | Статус |
|---|---|---|---|
| `source` | `"0x0003"` \| `null` | `getFwInfo` (0x0003, функция 1); пока не запрошено - `null` | нет (опрос не в `AgentSnapshot`) |
| `entities[].entity` | `main\|bootloader\|hardware\|touchpad\|optical\|softdevice\|rf_companion\|factory\|rgb_effect\|motor\|other:<n>` | `DeviceEntityType` (0x0003: 0-9; 10-15 - неименованный тип) | есть (`DeviceEntityType` в `gearport-hidpp`) |
| `entities[].name` | строка \| `null` | `{prefix}{number}.{revision}.{build}` (`DeviceEntityFirmwareInfo`) | нет (в `DeviceModelInfo` версии нет) |
| `entities[].build` | u16 \| `null` | `build` (0..=9999) | нет |
| `entities[].active` | bool | `active` (ровно одна активна) | нет |

`DeviceModelInfo::entity_count` (0x0003) - предел перебора; **есть**
в `gearport-core`, в `AgentSnapshot` - нет. `details.firmware` -
`null`, пока строка `firmware` обязательна `null` (контракт §7).

## 3. Батарея

Базовое поле `battery` (`DeviceRow`, `devinfo-live.md`) -
`{percentage, level, status}`; **есть** (`paired.battery`,
`0x1004`; для `StandaloneDevice` - обычно `null`). Расширение -
`details.battery`:

```json
"battery": {
  "percentage": 69,
  "level": "good",
  "status": "discharging",
  "attention": null,
  "voltage_mv": null,
  "rechargeable": null,
  "source": "0x1004"
}
```

| Поле | Тип | Источник | Статус |
|---|---|---|---|
| `percentage` | u8 \| `null` | `0x1004` (`BatteryInfo`); `0x1000`/`0x1001` - грубо | есть (в базовой строке) |
| `level` | `critical\|low\|good\|full\|unknown` | `0x1004` (`BatteryLevel`) | есть |
| `status` | `discharging\|charging\|charging_slow\|full\|error\|unknown` | `0x1004` (`BatteryStatus`) | есть |
| `attention` | `null\|"low"\|"critical"` | `BatteryInfo::attention()`: при не-зарядке ≤20 % - `low`, ≤10 % - `critical`; без `percentage` - по `level` (`critical`/`low`) | есть в `gearport-core`, не в `AgentSnapshot` |
| `voltage_mv` | u16 \| `null` | `0x1001` (`BatteryVoltageFeature`) | нет (фича есть, в срез - нет) |
| `rechargeable` | bool \| `null` | `0x1004::get_battery_capabilities` | нет |
| `source` | `"0x1004"\|"0x1000"\|"0x1001"\|null` | `0x1004` - основной; `0x1000` - фолбэк (у MX Master 2S); `0x1001` - напряжение | нет (маркер в срез) |

`0x1004` расширенные байты - `external_power_status` (всегда),
`fast_charging` (с версии фичи 4), `removable_battery` (с 5):
только сырые байты (`ExtendedBatteryStatus`), без интерпретации.
Устройство без батареи - `details.battery: null` (не `0`).

## 4. Серийники и приватность

Базовое поле `serial` (`DeviceRow`, `SerialPolicy`) - **есть**:
по умолчанию `null`, `--include-private` - значение, `--redact-serial`
- `"<redacted>"`; `private_suppressed` на обложке.

Источники `serial_number` (по категориям):

| Категория | Источник | Примечание |
|---|---|---|
| `paired` | `DeviceModelInfo::serial_number` (0x0003, функция 2, ≥ v4) | utf-8, 12 байт |
| `standalone` | `StandaloneDevice::serial_number` | по бэкенду; `unit_id` - 4 байта |
| `camera` | `Camera::serial_number` (USB iSerial) | `config_key()` c серийником - стабильный |
| `receiver` | `ReceiverInfo::unique_id` | только в `id` строки (`DeviceRoute::Display`) |

Расширение (`details.serial`) - только под `SerialPolicy`:

```json
"serial": { "value": null, "policy": "suppress", "source": "0x0003" }
```

Фикстуры - только `privacy_domain: synthetic_test_identity`
(`fixtures-replay.md` §1.1): реальные серийники трасс не проходят.

## 5. Ресивер

Базовые поля строки `category: "receiver"` (`receiver_row`) -
**есть**: `vid`, `pid`, `product`, `serial`, `transport` (бренд
реестра через `receiver_brand`: `bolt`/`unifying`/`nano`/
`lightspeed`/`unknown`).

Расширение (`details.receiver`):

```json
"receiver": {
  "brand": "lightspeed",
  "protocol": "unifying",
  "pairing_slots": 6,
  "slots_used": [1]
}
```

| Поле | Тип | Источник | Статус |
|---|---|---|---|
| `brand` | `bolt\|unifying\|nano\|lightspeed\|unknown` | `gearport_hid::find_receiver` | есть (`receiver_row.transport`) |
| `protocol` | `bolt\|unifying\|unknown` | `ReceiverProtocol` (`device-registry`) | нет в `AgentSnapshot` |
| `pairing_slots` | u8 \| `null` | `ReceiverDescriptor::pairing_slots`; неизвестно (Nano/Lightspeed - зависят от модели) - `null`; Bolt - 6 | нет в `AgentSnapshot` |
| `slots_used` | массив u8 | `DeviceInventory::paired` (слоты, включая офлайн) | нет в `AgentSnapshot` |

`unique_id` приёмника - в `id` строки (контракт §3), не в
`details`; сессия сопряжения - `AgentSnapshot::pairing`
(`Option<PairingPhase>`); в `details` - только «сопряжение сейчас
для этого приёмника».

## 6. Каналы: сессия, BT, слоты хостов

В контракте §3 `channel` = `{ "transport": {usb, equad, btle,
bluetooth}, "online": bool, "slot": u8|null, "route":
direct|receiver|bluetooth|raw }` - **нет** в `AgentSnapshot` и в
текущем `devices --json` (строка отдаёт `transport` строкой:
`paired_transport` через `model_info` + `wpid`, `route.rs`).
Расширение добавляет `details.channel` по контуру контракта и
дополняет его `live` - транспортом живой сессии.

### 6.1 Активная сессия (`details.channel`)

```json
"channel": {
  "transport": { "usb": false, "equad": true, "btle": false, "bluetooth": false },
  "online": true,
  "slot": 1,
  "route": "receiver",
  "live": "equad"
}
```

| Поле | Тип | Источник | Статус |
|---|---|---|---|
| `transport` | 4 булевых бита | `DeviceModelInfo::transports` (`DeviceTransports`) | есть (в код-модели, не в JSON) |
| `online` | bool | `PairedDevice::online` | есть (в код-модели, не в JSON) |
| `slot` | u8 \| `null` | `PairedDevice::slot` (`Direct`/`raw` - `null`; `Direct` - `0xff` self-index) | есть (в код-модели, не в JSON) |
| `route` | `direct\|receiver\|bluetooth\|raw` | `DeviceRoute` (`for_slot`/`direct`/`raw`) | есть (в код-модели, не в JSON) |
| `live` | `usb\|equad\|btle\|bluetooth\|"unknown"` | `DeviceModelInfo::transport_for_product_id(wpid)` - активная сессия | есть (в код-модели, не в JSON) |

Нет `model_info` (устройство офлайн, `hidpp10`) - `live: "unknown"`,
`details.channel: null`; строка `transport` при этом - `unknown`
(как в `paired_transport`).

### 6.2 Easy-Switch / `0x1815` (`details.hosts`)

`HostsInfoFeature` (`gearport-hidpp`): `host_count`, `current_host`,
`HostInfo` (индекс, `status`, `bus_type`, длина имени; чтение
имени - по 14 байт), `HostsInfoCapabilities`; `0x1814 ChangeHost` -
текущий слот, `ENHANCED_HOST_SWITCH`. Проекция **есть** в
`gearport-core` - `EasySwitchHosts`:

```json
"hosts": {
  "current": 1,
  "can_rename": true,
  "slots": [
    { "index": 0, "paired": true, "connection": "bolt", "name": "desktop", "os": "windows" },
    { "index": 1, "paired": true, "connection": "bluetooth", "name": "laptop", "os": "macos" },
    { "index": 2, "paired": false, "connection": "unknown", "name": null, "os": null }
  ]
}
```

| Поле | Тип | Источник | Статус |
|---|---|---|---|
| `current` | u8 \| `null` | `0x1815` (`current_host`) | нет в `AgentSnapshot` (`EasySwitchHosts` есть) |
| `slots[].paired` | bool | `HostSlotStatus` | нет в `AgentSnapshot` |
| `slots[].connection` | `unifying\|usb\|bluetooth\|bolt\|unknown` | `HostBusType`→`HostConnection` (`0x1815`) | есть (`HostConnection` в `core`) |
| `slots[].name`/`os` | строка \| `null` | `HostOsType`: `windows\|windows_embedded\|linux\|chromeos\|android\|macos\|ios\|webos\|tizen` | нет в `AgentSnapshot` |
| `can_rename` | bool | `HostsInfoCapabilities` (`SET_NAME`) | нет в `AgentSnapshot` |

### 6.3 События связи (`WirelessDeviceStatus`, `0x1d4b`)

`wireless_device_status` (ID `0x1d4b` в `gearport-hidpp`) -
`Reconnection`/`NoRequest` (+ причина, в т.ч. включение/выключение
питания): в `AgentSnapshot` не рендерится; в v1 - только `online`
строки.

### 6.4 Приватность

`unique_id`, `unit_id` - как в контракте §4 (по умолчанию `null`);
`details` - под `SerialPolicy`; «не выводное» (`ReceiverInfo::
unique_id`) - в `id` строки, не в поля.

## 7. Гарнитуры

`DeviceKind::Headset` - **есть** (в `DeviceKind` и в `capabilities`).
Что есть на сегодня:

- реестр `gearport-device-registry/src/headset.rs`: `G735 Gaming
  Headset` (046d:0ad8, `0xff00:0x0001`), `driver_id = "logitech-
  gaming-headset"`, `registry_model_id = "0ad8"`;
- **идентичность без управления**: донгл - сырой проприетарный
  протокол, не разобранный (шапка `headset.rs`: «no battery, mute, or
  sidetone control until the wire protocol is worked out»): для G735
  `details.battery`/`details.audio`/`details.channels` - `null`;
- сопряжение через приёмник (`Headset` в слот `paired`): `capabilities
  .sidetone` (0x8300) - **есть**; `gearport-hid::host` читает и
  пишет уровень сайдтона по маршруту; G733 на Windows - интерфейс
  только длинный (`gearport-hid/src/transport.rs`, #1957);
- UI гарнитуры - заготовка (`GEARPORT-CODE-MAP.md` §5).

Форма `details.headset` (заготовка, волна «Инспектор»):

```json
"headset": {
  "driver": "logitech-gaming-headset",
  "wire_protocol": "unknown",
  "model": "G735 Gaming Headset"
}
```

Гарнитура на приёмнике с 0x8300/0x8310 - см. §9 (аудио).

## 8. Камеры

`Camera` (`gearport-camera`, `Serialize`) - **есть**: `name`,
`unique_id`, `serial_number`, `vendor_id`, `product_id`,
`max_resolution`, `max_fps`; `config_key()` (стабильный: `camera:vid:
pid:serial:...`). `enumerate_cameras()` - по UVC (все 046d; реестр -
имена и панорама). `AgentSnapshot::camera_active` - **есть**
(роутинг подсветки).

Форма `details.camera`:

```json
"camera": {
  "unique_id": "…",
  "max_resolution": { "width": 1920, "height": 1080 },
  "max_fps": 30,
  "pan_tilt": "motor",
  "usb_link": { "speed": "high" },
  "authorization": "undetermined",
  "in_use": false,
  "controls": [
    { "id": "zoom", "range": { "min": 100, "max": 400, "default": 100 }, "current": 100, "auto": null },
    { "id": "focus", "range": { "min": 0, "max": 100, "default": 0 }, "current": 50, "auto": "on" }
  ]
}
```

| Поле | Тип | Источник | Статус |
|---|---|---|---|
| `unique_id`/`max_resolution`/`max_fps` | - | `Camera` | есть |
| `pan_tilt` | `digital\|unconfirmed` | `PanTilt`: `Digital` - панорама/наклон двигает окно кадрирования, `Unconfirmed` - не проверено (реестр `camera_pan_tilt()`) | есть (в `gearport-camera`/реестре), не в `AgentSnapshot` |
| `usb_link.speed` | `low\|full\|high\|super\|super_plus` | `UsbSpeed` (`usb_link()`: macOS, Windows) | есть (`UsbLink`), не в `AgentSnapshot` |
| `authorization` | `granted\|denied\|undetermined` | `CameraAuthorization` (AVFoundation) | есть (нет в `AgentSnapshot`) |
| `in_use` | bool | `cameras_in_use()` / `camera_active` | есть (`camera_active` в `AgentSnapshot`) |
| `controls[]` | 15 + авто | `CameraControl`/`CameraState`/`ControlRange`/`AutoToggle` | есть; `gearport camera get/set` |

`SerialPolicy` - на `serial_number` (USB iSerial) как на строку.
`StreamModes` - отдельная срез-запрос (не в `details`).

## 9. Аудио (сайдтон, эквалайзер, микрофон)

Фичи **есть** в `gearport-hidpp`, в `AgentSnapshot` - нет:

- `0x8300 Sidetone`: уровень `0..=100` (валидация; `set` - эхо
  устройства: G535 ~200 мс отдаёт прошлый уровень, замерено),
  `get_sidetone_mute`/`set_sidetone_mute` (маска);
- `0x8310 Equalizer` (v2): `band_count`, `db_range` (`0` =
  ±`db_range` через `effective_range()`), `db_min`/`db_max` (i8),
  `get_frequencies`, `get/set_frequency_gains`, `get/set_
  mic_noise_reduction`;
- `gearport-hid` - чтение/запись сайдтона по маршруту (`host.rs`);
  `gearport-device/src/write/sidetone` - запись;
  UI гарнитуры - заготовка.

Форма `details.audio`:

```json
"audio": {
  "sidetone": { "level": 60, "muted": false },
  "equalizer": {
    "band_count": 5,
    "band_hz": [100, 300, 1000, 3000, 10000],
    "db_range": 10,
    "mic_noise_reduction": false
  }
}
```

Гарнитура без 0x8300/0x8310 (напр. G735 через донгл):
`details.audio: null`.

## 10. Итоговые примеры

Формы - как в `devices.rs` сегодня (`device_rows` + обложка
`schema_version|source|count|private_suppressed|devices`,
`devinfo-live.md`) + `details` (заготовки). Поля `id`/`channel`
целевой формы контракта §3 - отдельная поверхность; в примерах
строки `devices --json` не показываются. Значения, не взятые из
фикстур/железа, помечены `[synthetic]`.

### 10.1 G502 X (приёмник C547 + слот 1)

Фикстура `g502-x-lightspeed-001`: приёмник C547 (Lightspeed,
`unique_id: 4F4C5201`), `wpid: 0x409f`, `model_ids: [16543 (eQuad),
49304 (USB), 0]`, батарея 69 % / good / discharging,
`serial_number: null`. Живые данные - `devinfo-live.md`.

```json
{
  "schema_version": 1,
  "source": "direct",
  "count": 2,
  "private_suppressed": true,
  "devices": [
    {
      "category": "receiver",
      "kind": "unknown",
      "vid": "046d",
      "pid": "c547",
      "product": "Lightspeed Receiver",
      "serial": null,
      "transport": "lightspeed",
      "driver": null,
      "battery": null,
      "firmware": null,
      "features_count": 0,
      "details": null
    },
    {
      "category": "paired",
      "kind": "mouse",
      "vid": "046d",
      "pid": "409f",
      "product": "G502 X LIGHTSPEED",
      "serial": null,
      "transport": "equad",
      "driver": null,
      "battery": { "percentage": 69, "level": "good", "status": "discharging" },
      "firmware": null,
      "features_count": 6,
      "details": {
        "firmware": null,
        "battery": {
          "percentage": 69, "level": "good", "status": "discharging",
          "attention": null, "voltage_mv": null, "rechargeable": null,
          "source": "0x1004"
        },
        "serial": { "value": null, "policy": "suppress", "source": "0x0003" },
        "receiver": null,
        "channel": {
          "transport": { "usb": false, "equad": true, "btle": false, "bluetooth": false },
          "online": true, "slot": 1, "route": "receiver", "live": "equad"
        },
        "hosts": null,
        "headset": null,
        "camera": null,
        "audio": null
      }
    }
  ]
}
```

(`attention: null` - 69 % > 20 %; `live: "equad"` - `wpid 0x409f`
совпадает со слотом eQuad `16543`; `features_count: 6` -
`[synthetic]`, фактический счётчик на этом ПК - `devinfo-live.md`.
`details.firmware: null`, пока строка `firmware` обязательна `null`
(контракт §7).)

### 10.1.0 G735 (гарнитура, идентичность)

Реестр `headset.rs`: `(046d:0ad8, 0xff00:0x0001, "G735 Gaming
Headset", "0ad8")`; `driver_id = "logitech-gaming-headset"`:

```json
{
  "category": "standalone",
  "kind": "headset",
  "vid": "046d",
  "pid": "0ad8",
  "product": "G735 Gaming Headset",
  "serial": null,
  "transport": "raw",
  "driver": "logitech-gaming-headset",
  "battery": null,
  "firmware": null,
  "features_count": 0,
  "details": {
    "headset": {
      "driver": "logitech-gaming-headset",
      "wire_protocol": "unknown",
      "model": "G735 Gaming Headset"
    },
    "battery": null,
    "audio": null,
    "hosts": null
  }
}
```

Эталонный `id` для `raw`-адреса - `raw 046d:0ad8 usage ff00:0001
(<identity>)` (контракт §3; `<identity>` - серийник ОС или
транзиентный ключ канала).

### 10.1.0 G710+ (046d:c24d, сырой)

`docs/specs/g710-protocol.md` (WP6): сырой HID (`0xff00`), не
HID++; в текущем коде не распознаётся (реестр - `g600` -
единственный `RawHid`): `HidOnlyProduct` (`gearport_hid::
enumerate_hid_only`), строка `category: "hid-only"` - **есть**
(`hid_only_row`, тест в `devices.rs`). После волны «G710» -
`category: "standalone"`, `id: "raw 046d:c24d usage ff00:NNNN
(<identity>)"` (NNNN - по захвату; `usage_id` не финален -
`g710-protocol.md` §3, §7):

```json
{
  "category": "standalone",
  "kind": "keyboard",
  "vid": "046d",
  "pid": "c24d",
  "product": "G710",
  "serial": null,
  "transport": "raw",
  "driver": null,
  "battery": null,
  "firmware": null,
  "features_count": 0,
  "details": null
}
```

### 10.1.0 Камера (C310, UVC)

Живой C310 (`devinfo-live.md`): `046d:081b`, `uvc`, `serial: null`.
`max_resolution`/`max_fps` - метаданные ОС; в примере значения
синтетические (`[synthetic]`).

```json
{
  "category": "camera",
  "kind": "camera",
  "vid": "046d",
  "pid": "081b",
  "product": "Logi C310 HD WebCam",
  "serial": null,
  "transport": "uvc",
  "driver": null,
  "battery": null,
  "firmware": null,
  "features_count": 0,
  "details": {
    "camera": {
      "unique_id": "synthetic",
      "max_resolution": { "width": 1280, "height": 720 },
      "max_fps": 30,
      "pan_tilt": null,
      "usb_link": { "speed": "high" },
      "authorization": "undetermined",
      "in_use": false
    },
    "serial": { "value": null, "policy": "suppress", "source": "uvc" }
  }
}
```

## 11. Правила совместимости

- Обложка, `schema_version: 1`, `ok`, `error.code` (строчные:
  `inventory_not_ready`, `device_not_found`, `device_offline`,
  `ambiguous_device`, ...) - как в контракте §1, §5; новые коды
  не вводить.
- Всё аддитивно: отсутствие - `null` или `[]`, `null` на обложке
  (в контракте - `[]`, не `null`).
- `details.firmware` - не вводить до волны «Инспектор» (контракт
  §7: `firmware: null`); до этого `firmware: null` всегда.
- Приватность - как в контракте §4, `SerialPolicy` (по умолчанию -
  `null`), `private_suppressed` - на `details`.
- Порядок строк - `receiver, paired, standalone, camera, hid-only`
  (`device_rows`, тест в `devices.rs`).
- Фикстуры: `fixtures/devices/`, `fixtures/raw-hid/`; реплей без
  железа - `gearport-qa::replay_fixture` и `gearport fixture`
  (`docs/specs/fixtures-replay.md`, `GEARPORT-CODE-MAP.md` §2).
- Имя - `gearport` (код) / `gearport` (целевое; волна
  «Переименование» не начата).

## 12. Границы v1/«Инспектор» (есть/нет)

Сводка (28.12.2026, сверено по `GEARPORT-CODE-MAP.md` §5.1 и
коду крейтов):

| Область | Есть в код-модели/фичах | Есть в `AgentSnapshot`/`devices --json` |
|---|---|---|
| Строка `devices[]` (`category`/`vid`/`pid`/...) | - | **есть** (`devices.rs`) |
| `inventory.{health,revision,device_count}` | `InventoryHealth`, `config_revision` | **нет** (строка `inventory`, тест `api`) |
| Прошивка (`0x0003` `getFwInfo`) | `DeviceEntityFirmwareInfo`, `entity_count` | **нет** (`firmware: null`, контракт §7) |
| Батарея `0x1004` (+`0x1000`/`0x1001`) | `UnifiedBattery`/`BatteryStatus`/`BatteryVoltage`, `attention()` | **частично** (`paired.battery`; 1.0 - `null`) |
| Ресивер (бренд/слоты/протокол) | `device-registry::receiver`, `gearport-hid::find_receiver` | **частично** (`receiver_row.transport` - бренд) |
| Каналы/Easy-Switch (`0x1814`/`0x1815`) | `EasySwitchHosts`, `HostConnection`, `WirelessDeviceStatus` | **нет** |
| Гарнитуры (`G735`) | реестр `headset`, `driver_id` | **частично** (`standalone.driver`, без управления) |
| Камеры | `Camera`, `CameraControl`, `UsbLink`, `StreamMode`, `camera_active` | **частично** (`camera_row`, `camera_active`) |
| Аудио (`0x8300`/`0x8310`) | `0x8300`/`0x8310`, запись сайдтона | **нет** |

Ожидающие волн: «Инспектор» (сводка v1), «G710» (`046d:c24d`,
`RawHid`, `usage_id` по захвату), «Переименование» (WP0.1:
`brand.rs`/`paths.rs` есть, бинари/integration - нет).