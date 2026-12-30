# Финальная живая проверка 0.1 (wave29/w8)

Дата: 2026-12-28 (RTZ 2). Worktree: `D:\work\gearport-wt\w8`, ветка
`wave29/w8`, база `55c981aa` (merge wave28: wave28/w9).
Сборка и тесты — только `D:\work\gearport\cargo-msvc.cmd`
(`stable-x86_64-pc-windows-msvc`). Бинарь: `target/release/gearport.exe`
(сборка `build --release -p gearport-cli --bin gearport`, 3m13s, из w8).

Основание: `plan-0.1.md` §10 (`C:\Users\Greensneak\Documents\Gearport\`).
Объём задачи: только read-only команды; записи не выполнялись.
Секреты: вывод всех команд маскирован по контракту §4 (`serial: null`,
`private_suppressed: true`); в отчёте нет приватных значений.

## 1. Окружение (только чтение)

| Факт | Значение |
|---|---|
| Приёмник C547 | `USB\VID_046D&PID_C547` (PnP, `Get-PnpDevice -PresentOnly`) |
| G710+ | `USB\VID_046D&PID_C24D` (+ MI_00/MI_01, PnP) |
| C310 | `USB\VID_046D&PID_081B&MI_02` (PnP) |
| G HUB | запущен: `lghub_agent` (30240), `lghub_system_tray` (73388), `lghub_updater` (52436) |
| Виртуальные | `LGHUBDEVICE\VID_046D&PID_C231/C232`, `LOGIDEVICE\...\C232` — только PnP, в инвентарь CLI не попадают |
| Агент Gearport | не запущен: `devices` печатает `source: direct` |

## 2. Фактический вывод команд

### 2.1 `gearport devices --json` — RC=0, `count: 4`, `source: direct`

| # | category | vid:pid | product | kind | ключевые поля |
|---|---|---|---|---|---|
| 1 | receiver | 046d:c547 | Lightspeed Receiver | unknown | `slots: {capacity: null, slots: [{slot: 1, product: "G502 X LS", online: false}]}`, `transport: lightspeed` |
| 2 | paired | 046d:409f | G502 X LS | mouse | `battery: null`, `firmware: null`, `features_count: 0` — мышь в спячке, поля честны |
| 3 | camera | 046d:081b | Logi C310 HD WebCam | camera | `transport: uvc`; `camera_audio.cameras[0]`: 10 UVC-контролов (exposure, brightness, contrast, saturation, sharpness, gain, white balance, power_line_frequency, low_light_compensation, backlight_compensation) |
| 4 | standalone | 046d:c24d | Logitech G710 Keyboard | **keyboard** | `transport: raw`; `g710: {leds: "0x02", m_keys_lit: 1, game_mode: null, backlight_report: 0}` — живой legacy-зонд |

`camera_audio.microphones`: 13 capture-эндпоинтов (2 `active`, 8
`notpresent`, 3 без `state`) — `list_microphones` не пуст, разрыв §10
закрыт на уровне энумерации. `headsets: []`.
`private_suppressed: true` по умолчанию; `schema_version: 1`.

### 2.2 `gearport receiver slots --json` — RC=0, `count: 0`

```
{"count": 0, "private_suppressed": true, "receivers": [], "schema_version": 1}
```

stderr: `receiver USB Receiver (c547) : slot read failed: receiver slot
read failed: no pairing slot could be read`. Та же картина, что в
волнах 18/25 (`72h-C-w3g.md`, `72h-final-demo.md`): `lghub_agent`
держит 0xB5-чтения ресивера. Поведение команды честное: RC=0,
пометка в stderr, пустой список; слот 1 (G502 X LS) при этом виден
в инвентаре `devices --json`.

### 2.3 `gearport g710 status` — RC=0, read-only

```
Logitech G710 Keyboard (G710+)
  M1-M3/M-R LEDs: 0x02 (1 of 4 bits lit)
  backlight report: 0x00 (GET answers the firmware default)
  game mode: not read
  notes: feature 5: expected 7 bytes, got 8
```

Живое чтение состояния работает: LEDs и backlight прочитаны;
`game mode` не декодируется — кадр feature 5 (7 ожидаемых байт,
получено 8), свершилось в `hw-g710-live.md`; запись в устройство не
выполнялась (задача — только чтение).

### 2.4 `gearport migrate detect --json` — RC=0

- `ghub.present: true` — `settings.db` (90 112 байт, `header_ok: true`),
  WAL 4 190 072 байт, `user_version: 0`, `db_pages: 22`, `page_size: 4096`;
- `lgs.present: true` — версия 9.04.49, `install_dir: C:\Program Files\Logitech Gaming Software`, `settings_json: true`, `profile_files: 1`, `ghub_devices_json_count: 38`, `registry_key_present: true`, `analytics: 0`, `secret_values_ignored: 0`;
- `conflict_ghub_lgs: true` — параллельная установка G HUB и LGS подтверждена;
- схема `gearport-migration-detection`, `schema_version: 1`, без секретных значений (`secret_values_ignored: 0`).

## 3. Матрица §10 — строка за строкой (сверка)

| Строка матрицы §10 | Факт (живой прогон 28.12.2026, w8) | Чем проверено | Статус |
|---|---|---|---|
| G502 X LS + C547: детект, слоты, категория mouse, `diag features/mouse-buttons/battery/dpi`, чтение DPI/кнопок, маскировка приватных полей | Детект есть (`paired`, `046d:409f`, `mouse`); слот 1 в `slots`; `battery/firmware/features_count` — `null`/`0` (мышь в спячке, честное состояние); приватные поля маскированы (`serial: null`, `private_suppressed: true`) | `gearport devices --json` (этот прогон); `docs/reports/hw-g502-fields.md` | ЧАСТИЧНО: детект и слоты — да; `diag *` и живой round-trip — ручной чек-лист `g502x-live-checklist.md` §8 |
| G710+ (046d:c24d): детект в `devices --json` и UI как keyboard/legacy; живое чтение (LED, game mode); запись — 0.1.0 | Строка есть: `standalone`, `kind: keyboard`, `pid: c24d`; живой зонд `gearport-legacy` прочитал `leds: 0x02`, `m_keys_lit: 1`, `backlight_report: 0` (`gearport g710 status`, этот прогон); `game_mode: null` (8-байтовый кадр не декодируется — `hw-g710-live.md`); запись с бэкапом/verify/rollback — 0.1.0 | `gearport devices --json`, `gearport g710 status` (этот прогон); `docs/reports/hw-g710-devices.md`, `hw-g710-live-proof.md` | ЧАСТИЧНО: детект и живое чтение — да; запись — 0.1.0 |
| Logi C310 + микрофон: камера в `devices --json` с контролами (exposure, brightness, …); микрофонный эндпоинт в `microphones`; `list_microphones` не пуст | Камера `camera`, `046d:081b`, 10 UVC-контролов (exposure, brightness, contrast, saturation, sharpness, gain, white balance, …); `microphones` — 13 эндпоинтов (2 `active`) — разрыв §10 «`microphones: []`» закрыт | `gearport devices --json` (этот прогон); `docs/reports/hw-c310-mic.md` | ЗАКРЫТО (в объёме 0.1): энумерация и чтение есть; живой set контроля/громкости — ручной шаг |
| C547 receiver: слоты и paired-устройства в CLI/UI; pair/unpair — dry-run; c231/c232 не путать с физическими | `devices --json`: `lightspeed`, слот 1 (G502 X LS) из инвентаря; `receiver slots --json` — живой 0xB5-чтение падает при запущенном G HUB (известное поведение этой машины, RC=0); `pair/unpair` — `--dry-run` по плану | `gearport devices --json`, `gearport receiver slots --json` (этот прогон); `72h-C-w3g.md`, `72h-final-demo.md`; `hw-matrix-status.md` §4 | ЧАСТИЧНО: слоты из инвентаря — да; живой 0xB5 — блокируется G HUB (ручной шаг: остановить `lghub_agent`) |
| Виртуальные G HUB/LGS (c231/c232): не показываются как физические | В `devices --json` нет `c231`/`c232` (только c547, 409f, 081b, c24d); PnP показывает `LGHUBDEVICE\VID_046D&PID_C231/C232` и `LOGIDEVICE\...\C232` — виртуальные ноды G HUB/LGS, в инвентарь CLI не попадают | `gearport devices --json` (этот прогон); `Get-PnpDevice -PresentOnly` (фильтр `VID_046D`) | ЗАКРЫТО: виртуальные не выказываются физическими |

## 4. Итог

- Все четыре команды отработали с RC=0; вывод зафиксирован без
  изменений, приватные значения маскированы.
- Строки матрицы §10, закрываемые чтением: закрыты (C310+микрофон,
  виртуальные). Частично остаются: G502 X (ручной чек-лист `diag`),
  G710+ (запись — 0.1.0; game mode — известный 8-байтовый кадр),
  живой 0xB5 слоты (блокируются запущенным G HUB).
- Разрывы §10 12:13: `microphones: []` — закрыт (13 эндпоинтов);
  `battery/firmware/features_count` у G502 X — по-прежнему `null`/`0`
  при спящей мыши (см. `hw-g502-fields.md`); G710+ живой синтез
  чтения — работает (`g710 status`).
- Правки кода не потребовались: зона изменений — только этот отчёт.