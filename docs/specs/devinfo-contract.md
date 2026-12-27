# Контракт JSON: `gearport devices --json` (целевое) и `openlogi api devices` (фактическое)

WP2 (72-часовой план). Статус: **контракт** — код не реализован;
реализация — волна «Инспектор» (WP2). В этом файле «сейчас» — уже
существующий код `openlogi api`, «v1» — целевая форма волны.

Материальная основа на текущий коммит:

- `crates/openlogi-cli/src/cmd/api.rs` — обложка `ApiCommand::{Status,
  Devices}` (`schema_version`/`ok`/`data`/`error`) и `exit_code`:
  успех — `0`, ошибка — `1`; `list` отдельно использует `2`
  («нет железа»), у `api` его нет;
- `crates/openlogi-cli/src/cmd/api/output.rs` — `envelope()`,
  `ApiError` (поле `code: &'static str`, **строчные** коды),
  `inventory_health()` — `scanning|ready|unavailable`, `devices()` —
  текущая проекция `data`;
- `crates/openlogi-core/src/device.rs` — `DeviceKind`, `BatteryInfo`,
  `Capabilities`, `DeviceModelInfo`, `DeviceTransports`,
  `PairedDevice`/`StandaloneDevice`, `ReceiverInfo`, `RawDeviceAddress`;
- `crates/openlogi-core/src/hid/route.rs` — `DeviceRoute`,
  `for_slot`, `Display` («`slot N on receiver <uid>`» /
  «`direct 046d:xxxx`» / «`raw …`»);
- `crates/openlogi-ipc/src/ipc.rs` — `AgentSnapshot`,
  `AgentStatus.inventory` (`InventoryHealth`), `AgentSnapshot.config_revision`;
- `fixtures/devices/g502-x-lightspeed-001/profile.json` (WP1) —
  фактические данные G502 X LS: приёмник C547 (Lightspeed,
  `unique_id: 4F4C5201`), wpid `0x409f`, `model_ids: [16543, 49304, 0]`,
  батарея 69 % / good / discharging;
- `docs/specs/g710-protocol.md` (WP6) — G710+ (`046d:c24d`) — сырой HID
  (usage page `0xff00`), **не** HID++ ни 1.0 ни 2.0; в текущем коде
  G710+ не распознаётся (нет записи в реестре, см. преамбулу `g710-protocol.md`
  и `G600` в `openlogi-device-registry` как единственный raw-прецедент);
- `docs/specs/fixtures-replay.md` §1.1 — `privacy_domain: synthetic_test_identity`.

Имя бина в коде — `openlogi`; `gearport` — целевое имя волны (переименование
не сделано). Приёмка WP2 в плане (строка 62
plan-72h-review): «на этом ПК `gearport devices --json` печатает
G710, G502 X и MX Brio» — выполнение разделами 2-6.

## 1. Обложка, единая для всех JSON-выводов

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {}
}
```

Ошибка:

```json
{
  "schema_version": 1,
  "ok": false,
  "error": { "code": "inventory_not_ready", "message": "..." }
}
```

Правила:

- `schema_version` присутствует всегда; текущий — `1`
  (`api/output.rs::envelope`).
- `error` содержит `code` (строка, см. §5) и `message`; опциональный
  `persistence` добавляется `ApiError::after_write` для записей,
  изменивших конфиг.
- Один JSON-объект на вызов, в stdout; в `data` перечни (`devices`,
  `lint`) не бывают `null`, а пустые.
- Ошибочный вывод использует тот же формат; `data` при `ok: false` не
  выводится.
- Приватные поля (серийники) не попадают в вывод по умолчанию (§4).

Exit-статус **сейчас** (`api.rs::run`): `0` — успех; `1` — ошибка.
`2` существует только у `list` («нет железа»). Таблица «отдельный код
на ошибку» (10/20) — предложение вне кода; в v1 не вводится, чтобы
не ломать `ExitCode`-контракт.

Единственное согласованное исключение: команда `migrate` имеет
собственный реестр кодов `2`-`6` (`migrate-contract.md` §7); там `2`
означает «нет источника», а не «нет железа». Прочие команды — `0`/`1`.

## 2. `devices --json`: обложка `data`

Сейчас `api devices` печатает:

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {
    "inventory": "ready",
    "devices": []
  }
}
```

`inventory` — **строка** `scanning|ready|unavailable`
(`InventoryHealth`, `openlogi-ipc/src/ipc.rs`; `api/output.rs::inventory_health`).
Тест `inventory_json_keeps_unknowns_and_does_not_open_devices`
(`api/tests.rs`) фиксирует эту форму.

Целевая форма v1 — тот же `data`, но `inventory` — объект:

```json
{
  "inventory": {
    "health": "ready",
    "revision": 3,
    "device_count": 2
  },
  "devices": []
}
```

В `devices` v1 — объекты из §3 (в текущей реализации — `id`, `name`,
`kind`, `online`, `battery`, `capabilities`, `light_capabilities`).

- `health` — `scanning|ready|unavailable` (та же строка, без новых
  значений; `probing`/`stale`/`empty`/`degraded`/`error` в коде нет);
- `revision` — `AgentSnapshot::config_revision` (ревизия `config.toml`,
  `openlogi-ipc`);
- `device_count` — число записей в `devices`.

## 3. Поле устройства (`devices[]`)

Статус: **есть** — уже в `api devices`; **нет** — только в v1.

| Поле | Тип | Nullable | Статус | Источник / примечание |
|---|---|---|---|---|
| `id` | string | нет | есть | Строка `DeviceRoute` (`for_slot` / `direct` / `raw` из `DeviceRoute::Display`); текущая форма — `slot <N> on receiver <uid>` (uid — серийник приёмника, `ReceiverInfo::unique_id`), `direct 046d:xxxx`, `raw …`. Стабильна для пары «устройство + приёмник»; переживает перезапуск агента (состав части маршрута в `PairedDevice`/`DeviceInventory` не меняется). |
| `name` | string | да | есть | `PairedDevice::codename` (опционально) / `StandaloneDevice::display_name`; `null` — нет. |
| `kind` | string | нет | есть | `DeviceKind` (`rename_all = "lowercase"`): `mouse, keyboard, numpad, presenter, remote, trackball, touchpad, tablet, gamepad, joystick, headset, camera, unknown, light`. |
| `online` | bool | нет | есть | `PairedDevice::online` / `StandaloneDevice::online`; `false` — слот сохранён, данных нет. |
| `battery` | object \| null | да | есть | `{ "percentage": u8 \| null, "level": "critical\|low\|good\|full\|unknown", "status": "unknown\|charging\|discharging\|full\|charging_slow\|error" }`. `percentage: null` — показания нет (устройство с грубым `level` или ещё без чтения); `online: false` ⇒ `null`. У `StandaloneDevice` поля `battery` нет вообще — `always null`. G502 X — есть; G710 — `null`. |
| `capabilities` | object \| null | да | есть | `PairedDevice::capabilities` / `StandaloneDevice::capabilities` (23 булевых поля, `device.rs::Capabilities`); `null` — не зондировано (нет ответа 0x0003, `hidpp10`, standalone). Если волна «Инспектор» в v1 отдаёт срез, значения в срезе обязаны совпадать с фикстурой (напр. `scroll_inversion: true` у G502 X). |
| `light_capabilities` | object \| null | да | есть | `StandaloneDevice::light_capabilities`; для `paired` — `null` (сейчас так). |
| `vendor_id` | u16 | нет | нет | `ReceiverInfo.vendor_id` (046d = 1133) — из фикстуры/JSON не выводится, v1 добавляет. |
| `product_id` | u16 | да | нет | USB-HID PID: у устройств на приёмнике — `model_ids` в USB-слоте (`DeviceModelInfo::model_ids[USB]`; G502 X LS — 49304); у `direct`/`raw` — `DeviceRoute::Direct{product_id}` / `RawDeviceAddress::product_id`. `null`, если не прочитан. |
| `wpid` | u16 | да | нет | `PairedDevice::wpid` — беспроводной PID (`0x409f` у G502 X LS); `null` для `hidpp10` и без ответа (`0x0003`); для G710 (не HID++) — `null`. |
| `model_id` | u16 | да | нет | `DeviceModelInfo::model_ids[0]` — первый ненулевой (`0x409f` у G502 X LS; слоты `model_ids` упакованы по возрастанию битов танспорт: BT, BTLE, eQuad, USB); `null` без `model_info`. |
| `serial` | string | да | нет | `DeviceModelInfo::serial_number` / `StandaloneDevice::serial_number` (0x0003) — **СКРЫТ по умолчанию**, §4. |
| `unit_id` | string (hex) | да | нет | `DeviceModelInfo::unit_id` / `StandaloneDevice::unit_id` (4 байта) — **СКРЫТ по умолчанию**, §4. |
| `firmware` | string | нет (в v1 всегда `null`) | нет | Зарезервировано (§7). |
| `reprogrammable_controls` | u8 \| null | да | нет | Число программируемых элементов `0x1b04` (таблица `0x1b04`); в `DeviceInspector`/`AgentSnapshot` сейчас нет. |
| `transport` | object | нет | нет | `{ "usb": bool, "equad": bool, "btle": bool, "bluetooth": bool }` (`DeviceTransports`, `device.rs`); v1 заполняет из `model_info.transports` (заполненный), для `raw` — `usb: true`, остальные `false`. |
| `channel` | object | нет | нет | `{ "transport": "usb\|btle\|equad", "online": bool, "slot": u8\|null, "route": "direct\|receiver\|bluetooth\|raw" }` — новая структура v1; в текущем JSON нет (у агентского `device_id`/`slot` сейчас прямой формат `DeviceRoute`). |

`vendor_id`/`id`: формат строки маршрута сейчас — `DeviceRoute::Display`
(`route.rs:233`), в т.ч. пробелы и нижний регистр (`direct 046d:c547`).
`for_slot` по умолчанию ведёт неизвестный приёмник к `Bolt`
(`route.rs:206`), а `unique_id: None` даёт `Direct` — v1-строка
формируется из этих же данных.

Standalone raw-HID (без приёмника; прецеденты — G600, целевой G710+) —
`DeviceRoute::RawHid`: `raw {vendor}:{product} usage {page}:{usage_id}
(<identity>)` (`route.rs:251`). Для G710+ `usage_id` фиксируется только
захватом волны «G710» (§6); до захвата `id` не финален — в `identity_ledger`
фикстуры G710 не проходит.

## 4. Приватность (флаги для серийников)

`serial_number` (0x0003, `DeviceModelInfo::serial_number` /
`StandaloneDevice::serial_number`) и `unit_id` (4 байта,
`DeviceModelInfo::unit_id` / `StandaloneDevice::unit_id`) в
`devices --json` **не выводятся по умолчанию**. Управление:

- `--include-private` — выводить `serial`/`unit_id` как есть (только
  диагностика, интерактивно);
- `--redact-serial` — маскировать значения строкой `"<redacted>"`
  (отличимо от `null`: `null` = данных нет);
- по умолчанию (без флагов): `serial: null`, `unit_id: null`, и в
  обложке `"private_suppressed": true`.

`ReceiverInfo.unique_id` — серийник приёмника, входит в `id`
(«`slot N on receiver <uid>`»); он в контейнере Diagnostics
исключён намеренно и в контракт `devices[]` как поле не выводится.

Фикстуры (`fixtures/`) не содержат реальных серийников —
`privacy_domain: synthetic_test_identity` (`fixtures-replay.md` §1.1);
реальные серийники трасса не проходит.

## 5. Формат ошибок

`ApiError` (`api/output.rs`) — `code` + `message` + опционально
`persistence`; коды **строчные** (без `to_string`, поле —
`&'static str`). Закрытый набор v1 в коде:

| `code` | Когда |
|---|---|
| `config_error` | невалидный конфиг / путь |
| `version_mismatch` | `ConnectError::Skew` (версия схемы/агента) |
| `agent_unavailable` | `ConnectError::Endpoint` (агент недоступен) |
| `handshake_failed` | `ConnectError::Handshake` |
| `timeout` | `ConnectError::Timeout` / `CallFailure::TimedOut` / `WriteError::RequestTimedOut` |
| `disconnected` | `CallFailure::Disconnected` |
| `inventory_not_ready` | `AgentStatus::inventory != Ready` |
| `device_not_found` | устройства нет в инвентаре (токенов `select_device`, `WriteError::DeviceNotFound`) |
| `device_offline` | устройство не отвечает (`select_device`, `WriteError::DeviceUnreachable`) |
| `ambiguous_device` | несколько совпадений (`select_device`, `WriteError::AmbiguousRawDevice`) |
| `unsupported_feature` | фича/устройство не поддерживается (`WriteError::*Unsupported`) |
| `invalid_value` | значение не принято устройством (`WriteError::DpiUnsupported`, `HostSlotEmpty`, `HostNameRejected`) |
| `readback_mismatch` | запись не подтверждена (`WriteError::*NotApplied`) |
| `identity_unavailable` | нет ключа идентификации (`persistence::DeviceEditError::NoConfigKey`) |
| `link_override` | конфликт переопределения ссылки (`persistence::DeviceEditError::LinkOverride`) |
| `device_error` | прочее (ветка `_`) |

`CONNECTION_ERROR`, `DEVICE_NOT_IN_INVENTORY`, `UNEXPECTED_RESPONSE` —
предложения вне кода; в v1 не вводить без изменения `ApiError`.

```json
{
  "schema_version": 1,
  "ok": false,
  "error": {
    "code": "inventory_not_ready",
    "message": "agent inventory is not ready; no device operation was attempted"
  }
}
```

Детали недоступности (какой `category` и `message` у `DeviceSlot`) в
JSON не выносятся; текст остаётся в `message`.

## 6. Примеры

### G502 X (`fixtures/devices/g502-x-lightspeed-001/profile.json`)

Данные — фикстура: `Direct` через `Receiver { product_id: 0xc547
(Lightspeed) }`, `unique_id: 4F4C5201`, wpid `0x409f`, `model_ids
[16543 (eQuad), 49304 (USB), 0]`, батарея 69 % / good / discharging,
`serial_number: null`. Выполнение приёмки WP2 «печатает G502 X» —
`openlogi api devices` (сейчас) или целевая `gearport devices --json`.

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {
    "inventory": { "health": "ready", "revision": 0, "device_count": 1 },
    "devices": [
      {
        "id": "slot 1 on receiver 4F4C5201",
        "kind": "mouse",
        "name": "G502 X LIGHTSPEED",
        "online": true,
        "vendor_id": 1133,
        "product_id": 49304,
        "wpid": 16543,
        "model_id": 16543,
        "serial": null,
        "unit_id": null,
        "firmware": null,
        "battery": { "percentage": 69, "level": "good", "status": "discharging" },
        "capabilities": {
          "buttons": false, "pointer": true, "lighting": false,
          "scroll_inversion": true, "hires_wheel": true,
          "report_rate": true, "onboard_profiles": true, "button_spy": true
        },
        "transport": { "usb": true, "equad": true, "btle": false, "bluetooth": false },
        "channel": { "transport": "equad", "online": true, "slot": 1, "route": "receiver" }
      }
    ]
  }
}
```

(`capabilities` — срез фикстуры; остальные поля `Capabilities`
 (`scroll_inversion`, `hires_wheel` — `true`) в срез не попали; полный
 список — `device.rs`. По умолчанию в обложке выводится
 `private_suppressed: true` (§4); в примерах этого раздела поле опущено
 для краткости.)

### G710+ (`docs/specs/g710-protocol.md`)

G710+ — `046d:c24d`, сырой HID (usage page `0xff00`), **не** HID++:
нет ответа 0x0003/0x1b04 ⇒ `capabilities: null`, `wpid: null`,
`battery: null`. **В текущем коде G710+ не распознаётся** (нет записи в
реестре; прецедент — G600, `0xc24a`/`0xff80:0x0080`,
`openlogi-device-registry::g600`). Распознавание G710+ — волна «G710»;
после неё устройство войдёт в `StandaloneDevice` (не `Direct` —
у `direct`-маршрута есть HID++), и `id` будет `RawHid`-строкой
(`route Display`): `raw 046d:c24d usage ff00:NNNN (<identity>)`
(NNNN — ещё не зафиксировано, `g710-protocol.md` §3, §7).

Ожидаемый вид после волны «G710» и захвата (`usage_id` подтверждён;
 `ff00:0000` и `(transient)` в `id` — плейсхолдеры до захвата, §3):

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {
    "inventory": { "health": "ready", "revision": 0, "device_count": 1 },
    "devices": [
      {
        "id": "raw 046d:c24d usage ff00:0000 (transient)",
        "kind": "keyboard",
        "name": null,
        "online": true,
        "vendor_id": 1133,
        "product_id": 49741,
        "wpid": null,
        "model_id": null,
        "serial": null,
        "unit_id": null,
        "firmware": null,
        "battery": null,
        "capabilities": null,
        "transport": { "usb": true, "equad": false, "btle": false, "bluetooth": false },
        "channel": { "transport": "usb", "online": true, "slot": null, "route": "raw" }
      }
    ]
  }
}
```

## 7. `firmware` (заготовка WP2)

Пока `firmware: null` всегда: `DeviceModelInfo`/`AgentSnapshot` не
несут версии прошивки. Кандидат — `DeviceInformation` (0x0003,
`entity_count` есть в `openlogi-hidpp`) + `0x0130` — **в текущем
форке не реализован** (в `openlogi-hidpp` нет). В v1 поле
зарезервировано, чтобы потребители не завязывались на позицию.

## 8. Контракт `migrate` (WP7, черновик) — ссылки на владельца

Команды `migrate` в CLI **нет** (в `Command` — `Api`, `List`,
`Backlight`, `Snapshot`, `Camera`, `Assets`, `Diag`, `Fixture`,
`Light`). Обложка и ошибки — как выше (§1, §5). Форму `data`, имена
полей и коды выхода задаёт `migrate-contract.md` (владелец контракта);
собственных примеров `detect`/`plan` этот раздел не держит (правило
single source of truth — обещание одно, владелец один):

- `migrate detect --json` — `data` = `DetectionReport`, обёрнутый в эту
  обложку (`migrate-contract.md` §1.1, §8);
- `migrate plan --json` — `data` = `MigrationPlan`
  (`migrate-contract.md` §3);
- `apply` / `verify` / `rollback` — та же обложка; формы `ApplyReport` /
  `VerifyReport` — `migrate-contract.md` §9 (приложение B);
- коды выхода `migrate` (2-6) — `migrate-contract.md` §7; `id` формы
  `migrate` (`046d:c547@mouse`) — новый формат волны «Миграция», не
  связанный с `devices[].id` (§3).

## 9. Соответствие коду (границы v1)

| Что | Где |
|---|---|
| JSON-обложка, `ApiError`, `ExitCode` | `crates/openlogi-cli/src/cmd/api.rs`, `…/cmd/api/output.rs` |
| `AgentSnapshot`, `InventoryHealth`, `config_revision` | `crates/openlogi-ipc/src/ipc.rs` |
| `DeviceKind`, `Capabilities`, `BatteryInfo`, `DeviceModelInfo`, `DeviceTransports`, `DeviceInventory`, `StandaloneDevice` | `crates/openlogi-core/src/device.rs` |
| `DeviceRoute` (`for_slot`, `direct`, `raw`, `Display`) | `crates/openlogi-core/src/hid/route.rs` |
| G502 X — данные фикстуры | `fixtures/devices/g502-x-lightspeed-001/profile.json` |
| G710+ — не распознан | `crates/openlogi-device-registry` (нет записи), `docs/specs/g710-protocol.md` |

Пробелы v1 (закрыть волной WP2): стабильный `id` (в `DeviceRoute::Display`
сейчас — форма с `slot N on receiver <uid>`); `vendor_id`/`product_id`/
`wpid`/`model_id`/`serial`/`unit_id`/`transport`/`firmware`/`reprogrammable_controls`/
`channel`/`private_suppressed` (в `AgentSnapshot` нет); `migrate`
(волна «Миграция»); распознавание G710+ (волна «G710»); имя
`gearport`.

## 10. Итог

- Обложка, `schema_version: 1`, строчные коды ошибок, `0`/`1` —
  существующий `api devices`, изменения — только аддитивные на поле
  `data` (реформу `inventory` из строки в объект v1 зафиксирует
  волна «Инспектор» до первого релиза v1).
- `devices --json` печатает `inventory.{health, revision,
  device_count}` + `devices[]`; приватные поля (серийники) скрыты по
  умолчанию, `--include-private`/`--redact-serial` — явный выбор.
- `migrate` — та же обложка, форма `data` — волна «Миграция» (WP7).
- Приёмка WP2: G502 X печатается сейчас; G710+ — после волны
  «G710» (распознавание + `RawHid`-маршрут).