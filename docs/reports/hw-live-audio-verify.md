# Волна 25 · железо — живая проверка `gearport devices --json` (C310 / C547 / G502 X)

- Ветка: `wave25/w7`, worktree `D:\work\gearport-wt\w7`.
- Дата: 28.12.2026.
- Сборка и тесты — только через `D:\work\gearport\cargo-msvc.cmd`.
- Зона: `docs/reports/hw-live-audio-verify.md` (этот отчёт) + два снимка
  живого вывода (`docs/reports/hw-live-*.json`). Код не менялся.

## 1. Сборка

`cargo-msvc.cmd build -p gearport-cli --bin gearport` — success
(`target/debug/gearport.exe`). Предупреждения: только служебное
`unused field description in workspace.package` — вне зоны задачи.

## 2. Живой прогон ( без агента )

`gearport devices --json` ( без `--include-private`), `source: direct`
(агент не запущен; камеры/микрофоны/гарнитуры читаются напрямую с хоста):

| # | category  | product               | vid:pid | transport   |
|---|-----------|-----------------------|---------|-------------|
| 1 | receiver  | Lightspeed Receiver   | 046d:c547 | lightspeed |
| 2 | paired    | G502 X LS (мышь)      | 046d:409f | unknown   |
| 3 | camera    | Logi C310 HD WebCam   | 046d:081b | uvc       |

`count: 3`, `schema_version: 1`, `private_suppressed: true`.
Снимок: `hw-live-devices.json`.

## 3. Факты по каждому пункту §10

### 3.1 Камера C310 в `camera_audio`

Присутствует. `hw-live-devices.json`:

- `name: "Logi C310 HD WebCam"`, `vendor_id: 1133` (`046d`),
  `product_id: 2075` (`081b`);
- `unique_id: \\?\usb#vid_046d&pid_081b&mi_00#…` (MI_00 — видеопоток);
- `usb_link: { speed: "USB 2.0 (480 Mbps)", super_speed_capable: false }`;
- `max_resolution: null`, `max_fps: null` — Windows-бэкенд не заполняет
  эти поля (известное ограничение `uvc_windows::camera_from_moniker`,
  не баг);
- `controls`: 10 контролов прочитаны (exposure, power_line_frequency,
  low_light_compensation, brightness, contrast, saturation, sharpness,
  gain, backlight_compensation, white balance) — чтение чтение,
  текущие значения совпадают с дефолтами.

### 3.2 Микрофон C310 в `camera_audio`

Присутствует. В `camera_audio.microphones` (13 точек) — точка
`USB\VID_046D&PID_081B&MI_02` (MI_02 — аудиоинтерфейс C310):

```
"name":      "Микрофон (Logi C310 HD WebCam)"
"state":     "active"
"is_default": true
"volume_pct": 76
"muted":     false
```

В `--include-private` выводе `--json` то же значение в `device_path`
(снимок: `hw-live-devices-priv.json`); по умолчанию `name`/`id`/
`device_path` скрыты `SerialPolicy::Suppress` — контракт §4
(`devinfo-contract.md`), не потеря данных.

### 3.3 Ресивер C547

Присутствует: строка `receiver`, `pid: c547`, `product: "Lightspeed
Receiver"`, `transport: lightspeed`, `slots.slots: [{slot: 1,
product: "G502 X LS", online: false}]`, `capacity: null` (для
Lightspeed число слотов не фиксируется строго — `receiver.rs`,
`pairing_slots() = None`). `features_count: 0`, `firmware: null`,
`battery: null` у слота и мыши — честное следствие том, что G502 X
сейчас офлайн (спит), как зафиксировано волной 24
(`hw-g502-fields.md`: повторные зонды устройство не подняли).

### 3.4 G502 X

Присутствует как `paired`, `pid: 409f` (046d:409f — wireless ID
«G502 X LS»). `battery: null`, `firmware: null`, `transport:
unknown` — та же причина: мышь сейчас офлайн (спит). Это
соответствует ожидаемому «мышь Logitech G502 X LIGHTSPEED» на
этом ПК.

### 3.5 Виртуальные c231/c232

**Отсутствуют.** Проверено четырьмя независимыми срезами:

1. `gearport devices --json` (обе политики) — в `devices[]` нет ни
   `c231`/`c232` (только c547, 409f, 081b); в `camera_audio` нет
   виртуальных камер;
2. `Get-PnpDevice -PresentOnly` (USB-классы): `VID_046D` даёт только
   `081B` (+MI_00/MI_02), `C547` (+MI_00/01/02/LAMPARRAY), `C24D`;
3. `HKLM\SYSTEM\CurrentControlSet\Enum\USB` — ключи `VID_046D&PID_*`:
   `081B`, `C24D`, `C547`; `C231`/`C232` отсутствуют;
4. Реестр `gearport-device-registry` — c231/c232 нигде не описаны.

Единственное историческое упоминание — `72h-E-w4.md:27` («рядом,
`PID_C232` (мышь)» — наблюдение чужой машины на момент волны E).
Сегодня на этом ПК `C232` нет ни в PnP, ни в реестре.

## 4. Тесты `gearport-camera`

`cargo-msvc.cmd test -p gearport-camera` — **84/84 зелёные**,
живые тесты (`reported_device_paths_are_bare_instance_ids`,
`audio_enumeration_survives_a_bare_thread`,
`repeated_audio_enumeration_keeps_the_apartment_balanced`,
`lists_do_not_panic_on_this_host`) проходят на живом железе
(C310 + C547). Снимок прогона в разделе 6.

## 5. Вывод

§10-факты подтверждаются полностью:

- камера C310 — есть, `camera_audio.cameras[0]`;
- микрофон C310 — есть, `camera_audio.microphones` (точка
  `USB\VID_046D&PID_081B&MI_02`, `active`, `is_default`);
- ресивер C547 — есть, `lightspeed`, слот 1 занял G502 X LS
  (`online: false` — мышь сейчас спит);
- G502 X — есть как `paired`, `046d:409f` (офлайн);
- виртуальные c231/c232 — **нет** (ни в JSON, ни в PnP, ни в
  реестре Windows, ни в реестре кода).

Багов в `gearport-camera` не обнаружено; код не менялся, тесты
добавлять не потребовалось — поведение совпало с контрактом
`camera-audio-info.md` и `devinfo-contract.md`.

## 6. Снимки прогона

- `hw-live-devices.json` — `gearport devices --json` (по умолчанию);
- `hw-live-devices-priv.json` — `gearport devices --json
  --include-private`.

Команда сборки: `cmd /c D:\work\gearport\cargo-msvc.cmd build -p
gearport-cli --bin gearport` / `… test -p gearport-camera`.
