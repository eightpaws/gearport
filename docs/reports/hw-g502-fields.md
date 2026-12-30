# Волна 24 · железо 0.1 — G502 X LS: поля `devices --json`

Ветка: `wave24/w2`, worktree `D:\work\gearport-wt\w2`. Дата: 28.12.2026.
База: `69473ea0` (merge wave23: wave23/w9). Сборка/тесты — только через
`D:\work\gearport\cargo-msvc.cmd`. Зона: `crates/gearport-cli/src/cmd/devices.rs`
+ этот отчёт; крейты не правились, секреты не выводились, ветку не пушили.

Имя бина в коде — `gearport` (пакет `gearport-cli`, `[[bin]]`).

## Что запросили

`§10 железо 0.1`: `gearport devices --json` отдаёт для G502 X LS пустые
`battery`, `firmware`, `features_count`. Задача — заполнить их живыми
запросами через существующие API `gearport-device`/`gearport-core`,
проверить на этом ПК read-only, написать тесты.

## Состояние железа на этом ПК (проверка, 28.12.2026, ~12:30-12:45)

`source: direct` (агент не запущен). Инвентарь:

| # | category | product | vid:pid | transport | battery |
|---|---|---|---|---|---|
| 1 | receiver | Lightspeed Receiver | 046d:c547 | lightspeed | — |
| 2 | paired | G502 X LS | 046d:409f | unknown | **null** |
| 3 | camera | Logi C310 HD WebCam | 046d:081b | uvc | — |

G502 X LS сейчас **офлайн**: слот 1 `online: false`, `features_count: 0`,
`firmware: null`, `transport: unknown` (нет `model_info`). Повторные
зонды (3+ прогонов `devices --json`, `list`, `diag battery --device G502`)
устройства не подняли: `Error: no online HID++ device found — is a Logi
device paired and awake?`. Мышь физически недоступна (спит/выключена);
пробелы в полях — честное следствие офлайна, не дефект проекции.

Ранее сегодня (волна 5, `docs/reports/devinfo-live.md`) мышь была онлайн:
`battery: 25 % / low / discharging`, `features_count: 6` — это живой
замер этим же стеком, когда устройство отвечало.

## Какие API заполняют каждое поле (существующие, read-only)

| Поле | Источник | Статус |
|---|---|---|
| `battery` | зонд инвентаря `0x1004` → `PairedDevice::battery` (`gearport_hid::enumerate`); диагностика: `gearport_hid::read_battery_raw` (строка) | **есть**: онлайн-устройство получает Reading от самого зонда; офлайн — `null` по контракту |
| `firmware` | `0x0003` `getFwInfo` → `gearport_hid::dump_firmware_entities` (`Vec<FirmwareEntity>`, `DeviceEntityType`) | вне `AgentSnapshot` — **заполняется живой доочиткой** (см. ниже) |
| `features_count` | `PairedDevice::capabilities` (23 булевых флага, зонд) | **есть**: онлайн — счётчик зонда (`6` у G502 X); офлайн — `0`. Осознанно НЕ дублируется обходом таблицы фич: это другой вопрос, чем «сколько возможностей зонд измерил» |

## Что сделано в коде (единственная правка — `devices.rs`)

1. `enrich_firmware` / `enrich_firmware_with` — живая доочитка
   `firmware`: для каждой онлайн-паренной строки, где `firmware` пуст,
   резолвится маршрут (`DeviceRoute::for_slot`) и один раз читается
   `gearport_hid::dump_firmware_entities` (0x0003, только чтение, ничего
   не пишется). Гейты: `online`, не `hidpp10`, строка пуста, маршрут
   резолвится (урок #1554: не адресовать приёмник вместо устройства).
   Ошибка чтения оставляет `null` — догадка не заполняет поле.
2. `firmware_version` — строка версии из дампа: активная сущность
   `{prefix}{number:02}.{revision:02}_B{build:04}` — та же форма, что
   печатает `diag features` (например `MPM17.00_B0008` у G502 X).
3. `run()` вызывает доочитку после `device_rows` — до сериализации JSON
   и до печати таблицы; `schema_version: 1` и обложка не тронуты.
4. Тесты (7 новых): форма активной сущности; молчащий/нечитаемый дамп →
   `null`; онлайн+маршрут → ровно один живой запрос; офлайн → запроса нет;
   `hidpp10` → запроса нет; ошибка чтения → `null`; нерезолвимый маршрут →
   запроса нет. Железо для тестов не нужно — читатель подменён (`FirmwareProbe`).

Что НЕ сделано и почему: `battery` и `features_count` не дублируются
живым чтением — их владельцем остаётся зонд (правило единого источника);
офлайн-устройство не ответит ни на один из этих запросов.

## Расхождения, которые надо зафиксировать Maintainer'у

- `docs/specs/devinfo-contract.md` §7 и `docs/specs/devinfo-extension.md`
  §2/§11 говорят: `firmware: null` до волны «Инспектор». Эта волна
  (24, «железо 0.1») явно заполняет поле живым чтением — контракт и
  спеку нужно править отдельным изменением (вне зоны этой ветки).
- Строка `firmware` остаётся `Option<String>`; структура
  `{"source": "0x0003", "entities": [...]}` из `devinfo-extension.md` §2 —
  предмет следующей волны («Инспектор»), не этой.

## Чем проверено

- `MSYS2_ARG_CONV_EXCL='*' MSYS_NO_PATHCONV=1 cmd /c 'D:\work\gearport\cargo-msvc.cmd test -p gearport-cli'` —
  325 passed, 0 failed (включая 7 новых тестов `cmd::devices`).
- `... cargo-msvc.cmd clippy -p gearport-cli --all-targets -- -D warnings` —
  чисто (единственное предупреждение — `unused field description`
  в корневом `Cargo.toml`, не наше, было до волны).
- `... cargo-msvc.cmd run -p gearport-cli --bin gearport -- devices --json` —
  read-only, exit 0: G502 X офлайн, строка остаётся `null/0` (честно);
  `diag battery --device G502` — `no online HID++ device` (доказательство
  офлайна, не ошибка кода).
- When the mouse wakes: тот же `devices --json` покажет
  `firmware: "<активная сущность>"`; `battery`/`features_count` заполнит
  зонд, как в `devinfo-live.md`.

## Коммит

`wave24: g502-device-fields` — `crates/gearport-cli/src/cmd/devices.rs`
(+ этот отчёт). Ветка `wave24/w2`, без пуша и без мержа.