# 72h-final-demo: фактический вывод demo dry-run (wave21/w7)

Дата: 28.12.2026. Ветка: `wave21/w7`, worktree `D:\work\gearport-wt\w7`.
База: `f05adf59` (merge wave20: wave20/w9).
Сборка: `D:\work\gearport\cargo-msvc.cmd` (VsDevCmd, `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`).
Режим: только чтение; `migrate apply` / `migrate convert` не вызываются.

Прогнал `scripts/demo-dry-run.cmd` целиком (7 шагов: сборка + 6 read-команд).
Полный артефакт - `docs\reports\demo-dry-run.log` (2482 строки), содержит
команду, код выхода, stdout+stderr каждой команды.

Прогон повторяет демо волны 18 (0408a9a1) на текущем HEAD; поведение
команд и контракта кодов 0/2 не изменились, номера команд и их имена
актуальны для текущего `openlogi-cli` (`devices`, `receiver slots`,
`migrate detect`, `migrate plan`, `migrate plan --source lgs`, `list`).

Отличие от волны 18: маскировку приватных значений (пути `C:\Users\<имя>`,
серийник приёмника, USB instance-путь камеры) выполняет сам скрипт
(PowerShell-фильтр в `:step`), а не ручная санитизация после прогона
(демо-ревью, замечание 1). Лог перезаписывается при каждом прогоне
и остаётся соответствующим контракту секретности без ручных правок.

## Итог прогона (контракт кодов 0/2)

| # | Команда | Код выхода |
|---|---------|------------|
| 1 | `cargo-msvc.cmd build -p openlogi --bin openlogi` | 0 |
| 2 | `openlogi devices --json` | 0 |
| 3 | `openlogi receiver slots --json` | 0 |
| 4 | `openlogi migrate detect --json` | 0 |
| 5 | `openlogi migrate plan --json` | 0 |
| 6 | `openlogi migrate plan --source lgs --json` | 0 |
| 7 | `openlogi list` | 0 |

Все семь шагов зелёные: сборка проходит, все команды внутри контракта 0/2.

## Наблюдения по факту

1. `receiver slots --json`: у ресивера 046d:c547 (Lightspeed) чтение слотов
   вернуло ошибку (`slot read failed: no pairing slot could be read`),
   результат - `count: 0`, `receivers: []`, код выхода 0 (в пределах
   контракта: команда не открывает запись и не падает). `devices --json`
   при этом показывает слот 1 (G502 X LS, `online: false`) из инвентаря;
   `capacity: null` у c547 - по реестру (для Lightspeed число слотов не
   зафиксировано). Поведение совпадает с волной 18.
2. `list` (текстовый режим): в логе серийник приёмника и USB instance-путь
   камеры маскируются фильтром скрипта (`[MASKED]`); `devices --json`
   скрывает сериалы (`serial: null`, `private_suppressed: true`,
   devinfo-contract §4). Замечание 2 демо-ревью (текстовый `list` печатает
   серийник) подтверждается скриптом: маскировка нужна именно в слое
   вывода, и теперь она внутри скрипта, а не в ручком шаге.
3. `migrate plan --source lgs --json`: план из LGS 9.04.49 построен,
   122 элемента (настройки, автозапуск, апплеты, макросы,
   привязки, DPI, подсветка), `backup` пуст, кросс-чеки
   `no-assignment-duplicates`, `autostart-matches`.
4. `migrate plan --json` (GHUB): `ok: true`, `errors: []`, 27
   назначений в профиле G502 X, `unmapped_assignments: []`.

## Секретность

- `serial: null` во всех JSON-секциях; `secret_values_ignored: 0`.
- В логе отсутствуют: `C:\Users\<имя>` (имя учётки Windows),
  серийник приёмника, USB instance-путь камеры - всё под `[MASKED]`.
- Проверка: `grep -c MASKED` = 5; имя учётки Windows - 0 вхождений;
  `password` / `token` / `api_key` - 0 вхождений в логе.

## Как повторить

    cd /d D:\work\gearport-wt\w7
    scripts\demo-dry-run.cmd

(Воспроизведение идёт из корня worktree; сборка всегда этого чекаута.
Повторный прогон безопасно перезаписывает лог маскированным выводом.)

## Фактический вывод (полный)

```text
===== demo-dry-run 28.12.2026 11:14:09,24 =====
worktree: D:\work\gearport-wt\w7
read-only dry-run; no write path invoked.
commit: f05adf59

----- [devices --json] -----
(inventory read from the direct; cameras, microphones and headsets read from the host)
{
  "camera_audio": {
    "cameras": [
      {
        "controls": [
          {
            "control": "exposure",
            "current": -6,
            "default": -6,
            "max": 0,
            "min": -13
          },
          {
            "control": "power_line_frequency",
            "current": 2,
            "default": 2,
            "max": 2,
            "min": 0
          },
          {
            "control": "low_light_compensation",
            "current": 1,
            "default": 1,
            "max": 1,
            "min": 0
          },
          {
            "control": "brightness",
            "current": 128,
            "default": 128,
            "max": 255,
            "min": 0
          },
          {
            "control": "contrast",
            "current": 32,
            "default": 32,
            "max": 255,
            "min": 0
          },
          {
            "control": "saturation",
            "current": 32,
            "default": 32,
            "max": 255,
            "min": 0
          },
          {
            "control": "sharpness",
            "current": 24,
            "default": 24,
            "max": 255,
            "min": 0
          },
          {
            "control": "gain",
            "current": 0,
            "default": 0,
            "max": 255,
            "min": 0
          },
          {
            "control": "backlight_compensation",
            "current": 1,
            "default": 1,
            "max": 1,
            "min": 0
          },
          {
            "control": "white_balance",
            "current": 4000,
            "default": 4000,
            "max": 10000,
            "min": 0
          }
        ],
        "max_fps": null,
        "max_resolution": null,
        "name": "Logi C310 HD WebCam",
        "product_id": 2075,
        "serial": null,
        "unique_id": null,
        "usb_link": {
          "speed": "USB 2.0 (480 Mbps)",
          "super_speed_capable": false
        },
        "vendor_id": 1133
      }
    ],
    "headsets": [],
    "microphones": [
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": false,
        "name": null,
        "state": "active",
        "volume_pct": 87
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": false,
        "name": null,
        "state": "disabled",
        "volume_pct": 54
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": false,
        "name": null,
        "state": "unplugged",
        "volume_pct": 71
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": true,
        "kind": "microphone",
        "muted": false,
        "name": null,
        "state": "active",
        "volume_pct": 76
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": null,
        "name": null,
        "state": "notpresent",
        "volume_pct": null
      },
      {
        "class": "AudioEndpoint",
        "device_path": null,
        "direction": "capture",
        "id": null,
        "is_default": false,
        "kind": "microphone",
        "muted": false,
        "name": null,
        "state": "unplugged",
        "volume_pct": 54
      }
    ]
  },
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
            "online": false,
            "product": "G502 X LS",
            "slot": 1
          }
        ]
      },
      "transport": "lightspeed",
      "vid": "046d"
    },
    {
      "battery": null,
      "category": "paired",
      "features_count": 0,
      "firmware": null,
      "kind": "mouse",
      "pid": "409f",
      "product": "G502 X LS",
      "serial": null,
      "slots": null,
      "transport": "unknown",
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
exit: 0  (allowed: 0 2)

----- [receiver slots --json] -----
receiver USB Receiver (c547) : slot read failed: receiver slot read failed: no pairing slot could be read
{
  "count": 0,
  "receivers": [],
  "schema_version": 1
}
exit: 0  (allowed: 0 2)

----- [migrate detect --json] -----
{
  "schema_version": 1,
  "kind": "gearport-migration-detection",
  "generated_at": "2026-12-28T08:14:10Z",
  "ghub": {
    "present": true,
    "settings_db": "C:\\Users\\[MASKED]\\AppData\\Local\\LGHUB\\settings.db",
    "size_bytes": 90112,
    "sha256": "9f9741c918e5e59b78f4d9e9e8c7a5bc366e122f66358053212519791567c5c6",
    "wal_bytes": 4190072,
    "wal_sha256": "1c65d84120c5545572f70707a8f6df9298a8dcf837d6766222c6d6cc50e88ad7",
    "shm_bytes": 32768,
    "header_ok": true,
    "user_version": 0,
    "db_pages": 22,
    "page_size": 4096
  },
  "lgs": {
    "present": true,
    "probe": "windows",
    "version": "9.04.49",
    "install_dir": "C:\\Program Files\\Logitech Gaming Software",
    "data_dir": "C:\\Users\\[MASKED]\\AppData\\Local\\Logitech\\Logitech Gaming Software",
    "registry_key_present": true,
    "settings_json": true,
    "profile_files": 1,
    "ghub_devices_json_count": 38,
    "analytics": 0,
    "analytics_first_time": 0,
    "other_value_names": [],
    "secret_values_ignored": 0,
    "subkeys": [
      "Audio Devices",
      "Log"
    ]
  },
  "conflict_ghub_lgs": true,
  "silent_mode_markers": {
    "analytics": 0,
    "analytics_first_time": 0
  }
}
exit: 0  (allowed: 0 2)

----- [migrate plan --json] -----
{
  "tool": "migrate_plan",
  "db": "C:\\Users\\[MASKED]\\AppData\\Local\\LGHUB\\settings.db",
  "db_size": 90112,
  "ok": true,
  "errors": [],
  "tables_used": [
    "data",
    "snapshots"
  ],
  "tables_not_whitelisted": [],
  "whitelist": {
    "tables": {
      "data": [
        "_id",
        "_date_created",
        "file"
      ],
      "snapshots": [
        "_id",
        "_date_created",
        "uuid",
        "label",
        "file"
      ]
    },
    "blob_keys": [
      "devices/known",
      "profiles"
    ],
    "slot_map": {
      "g1": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
      },
      "g10": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId"
      },
      "g11": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId"
      },
      "g2": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
      },
      "g3": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
      },
      "g4": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
      },
      "g5": {
        "target": "UNMAPPED",
        "confidence": "unmapped",
        "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
      },
      "g6": {
        "target": "ButtonId::G6",
        "confidence": "verified",
        "reason": ""
      },
      "g7": {
        "target": "ButtonId::G7",
        "confidence": "verified",
        "reason": ""
      },
      "g8": {
        "target": "ButtonId::G8",
        "confidence": "verified",
        "reason": ""
      },
      "g9": {
        "target": "ButtonId::G9",
        "confidence": "verified",
        "reason": ""
      },
      "scroll1": {
        "target": "WheelTilt/Scroll (кандидат)",
        "confidence": "inferred",
        "reason": "направление зависит от геометрии модели"
      },
      "scroll2": {
        "target": "WheelTilt/Scroll (кандидат)",
        "confidence": "inferred",
        "reason": "направление зависит от геометрии модели"
      }
    }
  },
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
  "profiles": [
    {
      "id": "420fd454-0c36-499d-bde4-146823b16147",
      "name": "PROFILE_NAME_DEFAULT",
      "applicationId": "420fd454-0c36-499d-bde4-146823b16147",
      "activeForApplication": true,
      "assignments": [
        {
          "slotId": "g502x-lightspeed_scroll1_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "WheelTilt/Scroll (кандидат)",
          "confidence": "inferred",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "направление зависит от геометрии модели"
        },
        {
          "slotId": "g502x-lightspeed_g3_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_scroll1_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040900000000",
          "card_in_db": false,
          "gearport_control": "WheelTilt/Scroll (кандидат)",
          "confidence": "inferred",
          "modifiers": [
            "m1"
          ],
          "reason": "направление зависит от геометрии модели"
        },
        {
          "slotId": "g502x-lightspeed_g1_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-020100000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g4_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g5_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g4_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-020400000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g9_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G9",
          "confidence": "verified",
          "modifiers": [
            "m1",
            "shifted"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g9_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-090100000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G9",
          "confidence": "verified",
          "modifiers": [
            "m1"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g11_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId"
        },
        {
          "slotId": "g502x-lightspeed_mouse_settings",
          "cardId": "126271fb-b6f0-47e5-b8f8-63f53c0ca7fb",
          "card_in_db": true,
          "gearport_control": "NOT-A-BINDING (настройка устройства)",
          "confidence": "settings",
          "modifiers": [
            "settings"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g7_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040b00000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G7",
          "confidence": "verified",
          "modifiers": [
            "m1"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g6_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G6",
          "confidence": "verified",
          "modifiers": [
            "m1",
            "shifted"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g8_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040c00000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G8",
          "confidence": "verified",
          "modifiers": [
            "m1"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g3_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-020300000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g2_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g5_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040300000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_scroll2_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "WheelTilt/Scroll (кандидат)",
          "confidence": "inferred",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "направление зависит от геометрии модели"
        },
        {
          "slotId": "g502x-lightspeed_g6_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-020500000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G6",
          "confidence": "verified",
          "modifiers": [
            "m1"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g1_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_scroll2_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040a00000000",
          "card_in_db": false,
          "gearport_control": "WheelTilt/Scroll (кандидат)",
          "confidence": "inferred",
          "modifiers": [
            "m1"
          ],
          "reason": "направление зависит от геометрии модели"
        },
        {
          "slotId": "g502x-lightspeed_g11_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040200000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId"
        },
        {
          "slotId": "g502x-lightspeed_g10_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-040100000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId"
        },
        {
          "slotId": "g502x-lightspeed_g2_m1",
          "cardId": "0f82f693-5b78-4cf5-867e-020200000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1"
          ],
          "reason": "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"
        },
        {
          "slotId": "g502x-lightspeed_g10_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "UNMAPPED",
          "confidence": "unmapped",
          "modifiers": [
            "m1",
            "shifted"
          ],
          "reason": "нет 1:1 ButtonId"
        },
        {
          "slotId": "g502x-lightspeed_g8_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G8",
          "confidence": "verified",
          "modifiers": [
            "m1",
            "shifted"
          ]
        },
        {
          "slotId": "g502x-lightspeed_g7_m1_shifted",
          "cardId": "0f82f693-5b78-4cf5-867e-090700000000",
          "card_in_db": false,
          "gearport_control": "ButtonId::G7",
          "confidence": "verified",
          "modifiers": [
            "m1",
            "shifted"
          ]
        }
      ]
    }
  ],
  "unmapped_assignments": [],
  "notes": [
    "read-only: settings.db открывается только на чтение; ничего не пишется",
    "значения секретных ключей не раскрываются",
    "маппинг на ButtonId: см. openlogi-core bindings/button.rs; UNPARSED = слот не распознан"
  ]
}
exit: 0  (allowed: 0 2)

----- [migrate plan --source lgs --json] -----
{
  "schema_version": 1,
  "kind": "gearport-migration-plan",
  "built_at": "2026-12-28T08:14:11Z",
  "source": {
    "id": "lgs",
    "version": "9.04.49"
  },
  "items": [
    {
      "id": "lgs-setting-current_profile_id",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:current_profile_id"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#current_profile_id"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-setting-profiler-defaultProfile",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:profiler.defaultProfile"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#profiler.defaultProfile"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-setting-profiler-lastProfile",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:profiler.lastProfile"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#profiler.lastProfile"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-autostart",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:mainapp.autostart"
      },
      "target": {
        "kind": "gearport-autostart",
        "path": "autostart.flag"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-setting-mainwindow-lastUsedDevice",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:mainwindow.lastUsedDevice"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#mainwindow.lastUsedDevice"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-gameapplet-75cbd8f8",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:gameApplets[\"C:|Program Files|Logitech Gaming Software|ArxApplets|Assetto Corsa|AssettoCorsaArxApplet.exe\"].launch.type"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#game-applets"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-gameapplet-a2723468",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:gameApplets[\"C:|Program Files|Logitech Gaming Software|ArxApplets|Audio Visualizer|Audio_Visualizer_Arx_Applet.exe\"].launch.type"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#game-applets"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-gameapplet-300db630",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:gameApplets[\"C:|Program Files|Logitech Gaming Software|ArxApplets|Counter Strike - GO|CS_GO_Arx_Applet.exe\"].launch.type"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#game-applets"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-gameapplet-213d98cd",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:gameApplets[\"C:|Program Files|Logitech Gaming Software|ArxApplets|Discord|logitechg_discord.exe\"].launch.type"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#game-applets"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-gameapplet-cbccbafe",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:gameApplets[\"C:|Program Files|Logitech Gaming Software|ArxApplets|Dota 2|Dota2ArxApplet.exe\"].launch.type"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#game-applets"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-gameapplet-690ad560",
      "source_ref": {
        "kind": "lgs-json-path",
        "path": "settings.json:gameApplets[\"C:|Program Files|Logitech Gaming Software|ArxApplets|Screen Sampler|ScreenSampler.exe\"].launch.type"
      },
      "target": {
        "kind": "gearport-profile",
        "path": "profile.json#game-applets"
      },
      "sha256": "b885df8b3473b49ba18868fa31e1d707c99bf8f9a77e83e3b091b73311fccf65"
    },
    {
      "id": "lgs-macro-{0E5FBC48-AEF2-4D47-AB9A-52FF8DE7A581}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[1]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{0E5FBC48-AEF2-4D47-AB9A-52FF8DE7A581}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{63BE7C7A-4937-4CC4-89A1-EA58900D686A}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[A]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{63BE7C7A-4937-4CC4-89A1-EA58900D686A}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{719E14B7-92C8-4231-AD72-C30450EBFC10}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[S]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{719E14B7-92C8-4231-AD72-C30450EBFC10}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{438FEFE1-A4AC-40C2-9247-B31379391066}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[D]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{438FEFE1-A4AC-40C2-9247-B31379391066}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{053C4FB8-E85A-4993-9C29-6E504C75DB2F}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{053C4FB8-E85A-4993-9C29-6E504C75DB2F}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{C76A7B08-F7A1-4CB1-A05B-F376B76FEB3C}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[G]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{C76A7B08-F7A1-4CB1-A05B-F376B76FEB3C}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{B6A5C255-A379-498D-AAD9-290F1EB43B98}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[LSHIFT]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{B6A5C255-A379-498D-AAD9-290F1EB43B98}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{474C3E34-3395-4059-93C8-3D4076673135}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Z]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{474C3E34-3395-4059-93C8-3D4076673135}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{AEB183E0-9019-4392-896B-4DAC8330FA67}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[X]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{AEB183E0-9019-4392-896B-4DAC8330FA67}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{0BD1FF8D-B460-46A4-9866-EAFB2ECF3617}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[C]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{0BD1FF8D-B460-46A4-9866-EAFB2ECF3617}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{33F8DE88-FEAC-42ED-BA8A-3C4755FA6D67}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[V]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{33F8DE88-FEAC-42ED-BA8A-3C4755FA6D67}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{244636E5-5C47-4982-8A76-E216A920F49F}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[2]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{244636E5-5C47-4982-8A76-E216A920F49F}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{6631B94C-725B-4541-B7FD-E0FEDA3156F3}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[LCTRL]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{6631B94C-725B-4541-B7FD-E0FEDA3156F3}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{93ECFD56-95ED-4B57-A385-8CF72DB5F6B6}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[LALT]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{93ECFD56-95ED-4B57-A385-8CF72DB5F6B6}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{012C64E4-210B-4199-97BC-F051CE3488E6}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[SPACEBAR]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{012C64E4-210B-4199-97BC-F051CE3488E6}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{CB9CC75B-A8ED-444E-8EDB-B28802D714CF}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[6]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{CB9CC75B-A8ED-444E-8EDB-B28802D714CF}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{D0AE6D96-FA68-44C3-9962-F25237E48823}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[7]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{D0AE6D96-FA68-44C3-9962-F25237E48823}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{6FDA729B-2DD1-4505-9693-A8D2CC88A956}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[8]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{6FDA729B-2DD1-4505-9693-A8D2CC88A956}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{D9ED5310-3F5A-42C8-803C-32CF24C0A3CE}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[W]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{D9ED5310-3F5A-42C8-803C-32CF24C0A3CE}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{088F6952-C5AF-4CD9-8596-C1744B12501F}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Q]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{088F6952-C5AF-4CD9-8596-C1744B12501F}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{35060C60-D9F5-4F61-B7F0-351005026E00}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[E]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{35060C60-D9F5-4F61-B7F0-351005026E00}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{CEBC90AE-8677-4F05-BA4F-A8436AC9EAB6}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[R]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{CEBC90AE-8677-4F05-BA4F-A8436AC9EAB6}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{569B3CF7-7D76-4E72-94A3-D8B6DA43C6A2}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[T]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{569B3CF7-7D76-4E72-94A3-D8B6DA43C6A2}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{7C5CEB62-4CC5-425F-A442-8ADB5C713D73}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[3]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{7C5CEB62-4CC5-425F-A442-8ADB5C713D73}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{585D6928-6DA4-4865-A4CD-6E6A40687F75}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[4]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{585D6928-6DA4-4865-A4CD-6E6A40687F75}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{FF54FEB5-843F-465A-B8BA-9CAA2C4B70B9}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F1]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{FF54FEB5-843F-465A-B8BA-9CAA2C4B70B9}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{1ED530F3-5A13-4EB1-800C-DF0D6873ED88}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F2]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{1ED530F3-5A13-4EB1-800C-DF0D6873ED88}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{002D4039-63A2-4FFB-B9A6-4F2337042B54}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F10]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{002D4039-63A2-4FFB-B9A6-4F2337042B54}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{E432B456-E65C-4009-9115-FFF884011BEF}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F11]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{E432B456-E65C-4009-9115-FFF884011BEF}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{A36371DC-A978-440E-85B5-336C2AFCA14F}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F12]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{A36371DC-A978-440E-85B5-336C2AFCA14F}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{793AC04D-F6DB-4E47-8D93-068B95FD54E3}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[5]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{793AC04D-F6DB-4E47-8D93-068B95FD54E3}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{2FDFE890-93C0-4BDB-851B-03D0E06337C1}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F7]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{2FDFE890-93C0-4BDB-851B-03D0E06337C1}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{23A95548-5C2F-423A-A76C-0A341F636BF5}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F8]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{23A95548-5C2F-423A-A76C-0A341F636BF5}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{A83EA296-1C6B-4523-996A-69D7830524CD}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F9]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{A83EA296-1C6B-4523-996A-69D7830524CD}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{5DAFA657-7E0B-4D37-9F7A-FA252ED551E6}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Щелчок левой кнопкой мыши]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{5DAFA657-7E0B-4D37-9F7A-FA252ED551E6}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{9D0F4485-F6CE-49AF-B3FB-328DBF996F1E}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Щелчок правой кнопкой мыши]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{9D0F4485-F6CE-49AF-B3FB-328DBF996F1E}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{8B615B23-6FDC-4430-9E57-E5CCBCAC4575}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Щелчок средней кнопкой]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{8B615B23-6FDC-4430-9E57-E5CCBCAC4575}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{A0D817F6-1D5D-483B-ADD0-2634CD93D42A}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Назад]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{A0D817F6-1D5D-483B-ADD0-2634CD93D42A}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{8B13562D-60F2-460F-9588-8C84168C81BC}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Вперед]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{8B13562D-60F2-460F-9588-8C84168C81BC}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{68A1C0B2-2996-4992-9CC5-3285AC8E9740}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Увеличить DPI]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{68A1C0B2-2996-4992-9CC5-3285AC8E9740}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{12C9716B-4D7A-4F6F-AF20-A0369219119A}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Уменьшить DPI]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{12C9716B-4D7A-4F6F-AF20-A0369219119A}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{89F0C712-9AF7-4099-9C53-1868BF5B9A4E}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[DPI по умолчанию]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{89F0C712-9AF7-4099-9C53-1868BF5B9A4E}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{53E81537-5916-4AB3-B052-ABF88B5DD218}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Переключатель режима (G300/s)]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{53E81537-5916-4AB3-B052-ABF88B5DD218}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{A1FEC5BC-9A8A-49C5-B085-0E2EDCEF1F55}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Изменение DPI]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{A1FEC5BC-9A8A-49C5-B085-0E2EDCEF1F55}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{28F1F32A-678A-4CD8-A0F4-41283A737EFC}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Циклическое изменение DPI]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{28F1F32A-678A-4CD8-A0F4-41283A737EFC}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{F7899D9E-8B25-45CB-B4BC-AAF99E4C87D4}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Копировать]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{F7899D9E-8B25-45CB-B4BC-AAF99E4C87D4}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{5638A489-F156-4122-A7DB-E0F880FACC0E}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Вставить]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{5638A489-F156-4122-A7DB-E0F880FACC0E}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{2F5C8F56-C184-4143-8852-2EB924626DCC}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Вырезать]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{2F5C8F56-C184-4143-8852-2EB924626DCC}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{D5AC487F-B970-4F70-9B59-6EC8A53684A4}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F1]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{D5AC487F-B970-4F70-9B59-6EC8A53684A4}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{015CB0BB-B7EB-4A20-BFFD-8825E388F894}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F2]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{015CB0BB-B7EB-4A20-BFFD-8825E388F894}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{7A014AFE-618E-43D6-B296-D61483211066}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F3]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{7A014AFE-618E-43D6-B296-D61483211066}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{DA05951F-18ED-44E6-9BA6-E08937AA880B}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F4]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{DA05951F-18ED-44E6-9BA6-E08937AA880B}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{4A68DBDE-D3B9-4E9E-A6D9-28EF552BE9DD}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F5]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{4A68DBDE-D3B9-4E9E-A6D9-28EF552BE9DD}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{1F2CC23B-86C8-4FBA-B4CE-9F025459FAE4}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F6]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{1F2CC23B-86C8-4FBA-B4CE-9F025459FAE4}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{9E4F6006-03FB-44AC-85CF-14A74BA0C126}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F7]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{9E4F6006-03FB-44AC-85CF-14A74BA0C126}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{3D087F0F-971C-4E23-860B-ACE762C96CC4}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F8]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{3D087F0F-971C-4E23-860B-ACE762C96CC4}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{E8744FC0-9710-45E8-A427-7BA80359FE68}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F9]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{E8744FC0-9710-45E8-A427-7BA80359FE68}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{D5A173BE-C5B3-4C75-89CE-162E33876F5B}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F10]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{D5A173BE-C5B3-4C75-89CE-162E33876F5B}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{E29676E8-DC26-4518-A319-952C4A3D3D35}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F11]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{E29676E8-DC26-4518-A319-952C4A3D3D35}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{7016AAD1-1A1C-4301-9441-1DB8A854E81E}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F12]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{7016AAD1-1A1C-4301-9441-1DB8A854E81E}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{0EF4BD7D-3402-4433-B6B0-5D301509417D}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[Циклическое переключение яркости (G560)]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{0EF4BD7D-3402-4433-B6B0-5D301509417D}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{B06BEC6C-12A7-4F2A-AC97-BBF7B7EDF353}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F3]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{B06BEC6C-12A7-4F2A-AC97-BBF7B7EDF353}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{33BDD50A-3E5C-4EE3-A440-91C2A94230CB}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[F4]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{33BDD50A-3E5C-4EE3-A440-91C2A94230CB}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{FA55D2A3-9611-4B9A-8705-17C74B82FB64}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[CLICK!!!!]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{FA55D2A3-9611-4B9A-8705-17C74B82FB64}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-macro-{035A0274-52FD-4530-A7B9-EB66B6BEB647}",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:macros/macro[click left]"
      },
      "target": {
        "kind": "gearport-macro",
        "path": "macros/{035A0274-52FD-4530-A7B9-EB66B6BEB647}"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button1",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button1']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button1"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button2",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button2']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button2"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button3",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button3']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button3"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button4",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button4']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button4"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button5",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button5']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button5"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button6",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button6']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button6"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button7",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button7']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button7"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button8",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button8']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button8"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-Button9",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='Button9']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/button9"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G1",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G1']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g1"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G10",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G10']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g10"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G11",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G11']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g11"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G12",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G12']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g12"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G13",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G13']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g13"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G14",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G14']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g14"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G15",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G15']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g15"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G16",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G16']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g16"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G17",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G17']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g17"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G18",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G18']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g18"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G19",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G19']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g19"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G2",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G2']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g2"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G20",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G20']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g20"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G21",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G21']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g21"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G22",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G22']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g22"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G23",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G23']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g23"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G24",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G24']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g24"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G25",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G25']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g25"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G26",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G26']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g26"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G27",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G27']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g27"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G28",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G28']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g28"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G29",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G29']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g29"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G3",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G3']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g3"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G4",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G4']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g4"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G5",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G5']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g5"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G6",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G6']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g6"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G7",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G7']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g7"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G8",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G8']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g8"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-binding-G9",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:assignments/assignment[@contextid='G9']"
      },
      "target": {
        "kind": "gearport-binding",
        "path": "bindings/g9"
      },
      "shift_states": [
        1,
        2,
        3
      ],
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-reportrate-Logitech.Gaming.Mouse.G600-1",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:pointers/pointer[@devicemodel='Logitech.Gaming.Mouse.G600']/mode[@shiftstate='1']/reportrate"
      },
      "target": {
        "kind": "gearport-dpi",
        "path": "dpi/Logitech.Gaming.Mouse.G600/reportrate"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-dpi-Logitech.Gaming.Mouse.G600-1",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:pointers/pointer[@devicemodel='Logitech.Gaming.Mouse.G600']/mode[@shiftstate='1']/dpitable"
      },
      "target": {
        "kind": "gearport-dpi",
        "path": "dpi/Logitech.Gaming.Mouse.G600/levels"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-reportrate-Logitech.Gaming.Mouse.G600-2",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:pointers/pointer[@devicemodel='Logitech.Gaming.Mouse.G600']/mode[@shiftstate='2']/reportrate"
      },
      "target": {
        "kind": "gearport-dpi",
        "path": "dpi/Logitech.Gaming.Mouse.G600/reportrate"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-dpi-Logitech.Gaming.Mouse.G600-2",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:pointers/pointer[@devicemodel='Logitech.Gaming.Mouse.G600']/mode[@shiftstate='2']/dpitable"
      },
      "target": {
        "kind": "gearport-dpi",
        "path": "dpi/Logitech.Gaming.Mouse.G600/levels"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-reportrate-Logitech.Gaming.Mouse.G600-3",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:pointers/pointer[@devicemodel='Logitech.Gaming.Mouse.G600']/mode[@shiftstate='3']/reportrate"
      },
      "target": {
        "kind": "gearport-dpi",
        "path": "dpi/Logitech.Gaming.Mouse.G600/reportrate"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-dpi-Logitech.Gaming.Mouse.G600-3",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:pointers/pointer[@devicemodel='Logitech.Gaming.Mouse.G600']/mode[@shiftstate='3']/dpitable"
      },
      "target": {
        "kind": "gearport-dpi",
        "path": "dpi/Logitech.Gaming.Mouse.G600/levels"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-backlight-Logitech.Gaming.Mouse.G300",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:backlight[@devicemodel='Logitech.Gaming.Mouse.G300']"
      },
      "target": {
        "kind": "gearport-backlight",
        "path": "backlight/Logitech.Gaming.Mouse.G300"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    },
    {
      "id": "lgs-backlight-Logitech.Gaming.Keyboard.G710",
      "source_ref": {
        "kind": "lgs-xml-path",
        "path": "./{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml:backlight[@devicemodel='Logitech.Gaming.Keyboard.G710']"
      },
      "target": {
        "kind": "gearport-backlight",
        "path": "backlight/Logitech.Gaming.Keyboard.G710"
      },
      "sha256": "cda36a8cf3c97e96f3c30c9c0e1af82b569eafb10f22a14fa03660fee47ffeff"
    }
  ],
  "backup": [],
  "crosschecks": [
    {
      "name": "no-assignment-duplicates"
    },
    {
      "name": "autostart-matches"
    }
  ]
}
exit: 0  (allowed: 0 2)

----- [list] -----
(no agent reachable — reading hardware directly)
Lightspeed Receiver ([MASKED], vid=046d pid=c547)
  └─ slot 1 ○ G502 X LS (mouse, wpid=409f, battery=—)

Cameras (1 Logitech UVC)
  └─ ● Logi C310 HD WebCam (camera, vid=046d pid=081b, id=[MASKED])
exit: 0  (allowed: 0 2)

```
