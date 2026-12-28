# 72h-C-w9d: живой read-only прогон `devices --json` + `migrate plan --json` (WP2)

Дата: 28.12.2026. Ветка: `wave15/w9`, worktree `D:\work\gearport-wt\w9`.
Зона: только `docs/reports/72h-C-w9d.md` (этот файл). Код не менялся;
записи на устройство и в конфиги не было.

## Что сделано

Собран бинарь `gearport` (crate `openlogi-cli`, `[[bin]] name = "gearport"`)
и на этом ПК прогнаны две read-only команды с фиксацией вывода.

### Сборка

Команда (в кавычках, из каталога бинаря):

    D:\work\gearport\cargo-msvc.cmd build -p openlogi-cli --release

`Finished release profile [optimized] ... in 3m 03s`, артефакт
`target/release/gearport.exe` (12 376 576 байт, 28.12.2026 08:02).

### Команда 1: `gearport devices --json`

Exit 0. Инвентарь прочитан **напрямую** (агент не запущен, `--json`
репортит `"source": "direct"`):

    (inventory read from the direct)
    {
      "count": 3,
      "devices": [
        {
          "battery": null,
          "category": "receiver",
          "features_count": 0,
          "firmware": null,
          "kind": "unknown",
          "pid": "c547",
          "product": "Lightspeed Receiver",
          "serial": null,
          "slots": {
            "capacity": null,
            "slots": [
              {
                "online": true,
                "product": "G502 X LIGHTSPEED",
                "slot": 1
              }
            ]
          },
          "transport": "lightspeed",
          "vid": "046d"
        },
        {
          "battery": {
            "level": "low",
            "percentage": 24,
            "status": "discharging"
          },
          "category": "paired",
          "features_count": 6,
          "firmware": null,
          "kind": "mouse",
          "pid": "409f",
          "product": "G502 X LIGHTSPEED",
          "serial": null,
          "slots": null,
          "transport": "equad",
          "vid": "046d"
        },
        {
          "battery": null,
          "category": "camera",
          "features_count": 0,
          "firmware": null,
          "kind": "camera",
          "pid": "081b",
          "product": "Logi C310 HD WebCam",
          "serial": null,
          "slots": null,
          "transport": "uvc",
          "vid": "046d"
        }
      ],
      "private_suppressed": true,
      "schema_version": 1,
      "source": "direct"
    }

Факты по G502 X через C547 (слоты ресивера):

- Ресивер `046d:0xc547`, `transport=lightspeed`, `category=receiver`.
- Слот 1, `online: true`, продукт `G502 X LIGHTSPEED`.
- `slots.capacity: null` — совпадает со спекой
  `docs/specs/receiver-slots.md` и отчётом 72h-C-w6g:
  `pairing_slots()` для C547 = `None`, слот-ёмкость не записана.
- Сама мышь `046d:0x409f` спарена по `transport=equad`,
  `category=paired`, батарея `low` (24 %, `discharging`) — факт,
  зафиксированный для следующего чтения, не для записи.
- Третье устройство в инвентаре — `046d:0x081b` Logi C310 HD WebCam
  (`category=camera`, `transport=uvc`); к G502/G710 отношения не имеет.

### G710: в живом инвентаре не отображается

`devices --json` вернул ровно 3 объекта (receiver + mouse + camera),
**G710+ (`046d:c24d`) в живом перечислении этого ПК отсутствует**.

Это ожидаемое поведение, а не регрессия команды:

- G710+ — сырой HID (`usage page 0xff00`), **не** HID++
  (`docs/specs/devinfo-contract.md` §275, `docs/specs/g710-protocol.md`):
  устройства этого класса не попадают в стандартное перечисление
  `devices`; для них в контракте предусмотрен `route Display` вид
  `raw 046d:c24d usage ff00:NNNN`.
- В `crates/openlogi-device-registry` записи `c24d` нет (проверено
  `grep -rn c24d` по крейту — 0 совпадений); G710+ описан только в
  `fixtures/devices/g710-001` (синтетический, `fixtures/README.md`).
- В этом прогоне G710+ к ПК не подключён; живой захват через
  USBPcap не выполнялся (см. 72h-E, отчёт 72h-B-волны).

Вывод: по G710 фиксируется факт **отсутствия** в живом инвентаре
`devices --json` на этом ПК; источник данных по G710 — спеки и
фикстуры, а не живое перечисление.

### Команда 2: `gearport migrate plan --json`

Exit 0, JSON валиден, секреты замаскированы. Ключевые поля:

    {
      "tool": "migrate_plan",
      "db": "C:\\Users\\Greensneak\\AppData\\Local\\LGHUB\\settings.db",
      "db_size": 90112,
      "ok": true,
      "errors": [],
      "tables_used": ["data", "snapshots"],
      "tables_not_whitelisted": [],
      ...
      "devices": [
        {
          "baseModelId": "g502x_lightspeed",
          "gearport_device_hint": "g502x_lightspeed",
          "modelId": "g502x_lightspeed",
          "plan_type": "MOUSE (lightspeed)",
          "signature": "[СЕКРЕТ - замаскирован, str, sha256:e6c47f80847d]",
          "type": "MOUSE"
        }
      ],
      ...
      "unmapped_assignments": [],
      "notes": [
        "read-only: settings.db открывается только на чтение; ничего не пишется",
        "значения секретных ключей не раскрываются",
        "маппинг на ButtonId: см. openlogi-core bindings/button.rs; UNPARSED = слот не распознан"
      ]
    }

Разбор слотов (профиль `PROFILE_NAME_DEFAULT`, 27 назначений):

- `verified` (8): `g6`–`g9` (каждый с `m1` и `m1_shifted`) →
  `ButtonId::G6..G9`.
- `inferred` (4): `scroll1/2` (+ m1, m1+shifted) →
  `WheelTilt/Scroll (кандидат)`, «направление зависит от геометрии модели».
- `unmapped` (14): `g1`–`g5`, `g10`, `g11` (каждый с `m1` и
  `m1_shifted`) — «нет 1:1
  ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности»
  (у `g10/g11` — просто «нет 1:1 ButtonId»).
- `settings` (1): `mouse_settings` → `NOT-A-BINDING (настройка
  устройства)`, `card_in_db: true` (единственный `card_in_db: true`).

Итого по профиля: `activeForApplication: true`,
`card_in_db: false` у биндов; `unmapped_assignments: []`.

Свойства режима: `tables_used = [data, snapshots]`,
`tables_not_whitelisted = []` (весь прочитанный контент внутри
белого списка, включая `blob_keys: [devices/known, profiles]`);
подпись плана — `sha256:e6c47f80847d` (значение скрыто, только
хэш). `migrate plan` работает только с `settings.db` G HUB; для
этого ПК источник — `g502x_lightspeed`.

## Чем проверено

1. Сборка: `D:\work\gearport\cargo-msvc.cmd`, `build -p openlogi-cli
   --release` — exit 0, `target/release/gearport.exe` существует.
2. `gearport devices --json` — exit 0; JSON разобран python-ом
   (`json.load` — без ошибок), вывод в отчёте приведён дословно.
3. `gearport migrate plan --json` — exit 0; JSON разобран python-ом
   (без ошибок), состояние `ok: true`, `errors: []`.
4. Симметричная проверка РЕЕСТРА (только чтение):
   `grep -rn c24d crates/openlogi-device-registry/` — 0 совпадений
   (G710+ в реестр не входит); `fixtures/README.md:285` — G710-001
   синтетический, живого захвата нет.
5. Режим read-only подтверждён: `migrate plan` открывает `settings.db`
   только на чтение (описано в `notes`); `devices --json` не открывает
   устройства на запись (код `crates/openlogi-cli/src/cmd/devices.rs`);
   `apply` не вызывался, конфиги не тронуты.

## Ограничения

- Агент не запущен: инвентарь прочитан напрямую
  (`"source": "direct"`); для API-ветки (`api devices`) нужен
  работающий `openlogi-agent`, в этом прогоне не запускался.
- G710+ физически не подключён к этому ПК в момент прогона; живой
  инвентарь по нему отсутствует (см. выше).

## Итог

`devices --json`: 3 устройства, G502 X через C547 слот 1 online,
`slots.capacity = null`. `migrate plan --json`: `g502x_lightspeed`,
8 `verified` / 4 `inferred` / 14 `unmapped` / 1 `settings`
(27 назначений),
`unmapped_assignments = []`. G710+ в живом инвентаре отсутствует.
Обе команды — exit 0, без записи.