# JSON устройств: камеры, микрофоны и гарнитуры в `gearport devices --json`

WP6 (72-часовой план, волна 16). Статус: **спека** — код не менялся,
сборка/тесты не выполнялись (документ).

Область: как классы устройств «вебкамеры / микрофоны / гарнитуры»
выглядят в JSON `gearport devices --json` — строки `data.devices[]`,
объект `data.camera_audio` и `details`-поля — и как это совмещается
с `docs/specs/devinfo-contract.md` (далее «контракт»: обложка,
`SerialPolicy`, коды ошибок) и `docs/specs/devinfo-extension.md`
(далее «расширение»: `details`, `details.camera`, `details.headset`,
`details.audio`). Источники чтения (Windows: DirectShow,
Config Manager, MMDevice) и формы полей сбора — `camera-audio-info.md`
(далее «WP11-спека»); WP6-спека не дублирует их поля, а фиксирует,
что и в каком виде попадает в `gearport devices --json`.

## 1. Владелец формы

| Область | Владелец |
|---|---|
| обложка, `schema_version`, `ok`, `error`, `SerialPolicy`, коды ошибок, `firmware: null` | контракт §1, §4, §5, §7 |
| `details`, `details.camera/…`, `details.headset`, `details.audio` | расширение §7-§9 |
| `data.camera_audio` (объект `cameras[]`/`audio_endpoints[]`/`headsets[]`), формы полей `name/id/kind/direction/state/volume_pct/…` | WP11-спека §2 |
| **строка `data.devices[]` (что и в каком виде печатает `gearport devices --json`)** | **эта спека (§2-§4)** |

## 2. Что печатает `gearport devices --json` (факт, 28.12.2026)

Целевой бинарь волны — `gearport` (`openlogi-cli/Cargo.toml`,
`[[bin]] name = "gearport"`, волна 11). Код один: `openlogi_cli`
(`crates/openlogi/src/main.rs` вызывает `openlogi_cli::run()`),
поэтому `openlogi` и `gearport` печатают одинаковую строку;
`git-orport`-имя в отчётах означало `gearport`.

Обложка (`crates/openlogi-cli/src/cmd/devices.rs`, `run`):

```json
{
  "schema_version": 1,
  "source": "direct",
  "count": 1,
  "private_suppressed": true,
  "devices": [ "DeviceRow…" ]
}
```

Одна строка — `DeviceRow`: `category`, `kind`, `vid`, `pid`,
`product`, `serial` (под `SerialPolicy`), `transport`, `driver`
(опционально), `battery`, `firmware` (всегда `null`, контракт §7),
`features_count`, `slots` (только у `receiver`).

### 2.1. Классы и строки

| Класс | `category` | `kind` | `transport` | Источник строки |
|---|---|---|---|---|
| Вебкамера (UVC) | `camera` | `camera` | `uvc` | `camera_row` (`openlogi_camera::enumerate_cameras`) |
| Гарнитура Logitech (донгл, сырой HID) | `standalone` | `headset` | `raw` | `standalone_row` (`driver: "logitech-gaming-headset"`, `features_count: 0`) |
| Гарнитура на приёмнике | `paired` | `headset` | `equad`/`btle`/… | `paired_row` (аудио-фичи 0x8300/0x8310 — `details.audio`, расширение §9) |
| Микрофон (MMDevice `eCapture`-точка) | — | — | — | **не попадает**: `list_microphones` не рендерится (`devices.rs` его не вызывает) |

`DeviceKind` (`openlogi-core/src/device.rs`): `Headset`, `Camera`
есть; **микрофона в `DeviceKind` нет** — MMDevice-точки (микрофон/
гарнитура/колонка) в `devices[]` строку не дают; для них есть
`AudioKind` (`microphone|headset|speaker`) в
`openlogi-camera/src/inventory.rs` и вариант с `data.camera_audio`
(§3).

Порядок строк: `receiver`, `paired`, `standalone`, `camera`,
`hid-only` (`device_rows`; расширение §11).

### 2.2. Приватность (наследует контракт §4)

- `serial` (USB iSerial камеры, `model_info` приёмника): по умолчанию
  `null`; `--include-private` — значение; `--redact-serial` — `<redacted>`;
  `private_suppressed: true` на обложке.
- `unique_id` камеры (путь ОС с USB-локацией), `id` MMDevice-точки,
  `device_path` (PnP instance id) — если содержат серийник, не
  выводятся по умолчанию; пример: `devinfo-extension.md` §4
  (`details.serial.policy = "suppress"`).
- `ContainerId` — не выводить (`camera-audio-info.md` §3).

## 3. `data.camera_audio` (предложение; форма — WP11-спека §2)

WP11-спека вводит объект `data.camera_audio` с `cameras[]`,
`audio_endpoints[]`, `headsets[]`. Через `gearport devices --json` он
попадает только аддитивно: текущая обложка (`§2`) не содержит
`data` — формы `DeviceRow`-строки его не заменяют.

Минимальная аддитивная форма (волна «Инспектор», расширение §12
«нет»):

```json
{
  "schema_version": 1,
  "source": "direct",
  "count": 1,
  "private_suppressed": true,
  "camera_audio": {
    "cameras": [ "…форма WP11-спеки §2…" ],
    "audio_endpoints": [ "…форма WP11-спеки §2…" ],
    "headsets": [ "…форма WP11-спеки §2…" ]
  },
  "devices": [ "…§2…" ]
}
```

(Ключ `camera_audio` — на обложке рядом с `devices`, аддитивно;
покрытие полей — WP11-спека §2: `CameraInfo` (`name`, `unique_id`,
`serial` (приватный), `vendor_id`, `product_id`, `max_resolution`,
`max_fps`, `usb_link`, `controls[]`), `AudioEndpointInfo` (`name`,
`id`, `kind`, `direction`, `state`, `is_default`, `volume_pct`,
`muted`, `device_path`, `class`), `HeadsetInfo` (`name`, `driver_id`,
`vendor_id`, `product_id`, `managed`, `device_path`). Микрофон —
это `audio_endpoints[]`-запись с `kind: "microphone"` и
`direction: "capture"`; отдельного массива `microphones[]` у
владельца формы нет. Дублировать поля здесь не нужно.)

## 4. `details` (расширение §7-§9; этот файл — подтверждение границы)

Для классов этой спеки `details` уже описаны владельцем (расширение):

- `details.camera`: `unique_id`, `max_resolution` (`{width,height}`),
  `max_fps`, `pan_tilt` (`digital|unconfirmed`), `usb_link`,
  `authorization`, `in_use`, `controls[]` (extension §8);
- `details.headset`: `driver`, `wire_protocol: "unknown"`, `model`
  (extension §7) — `managed: false`;
- `details.audio`: `sidetone` (0x8300), `equalizer` (0x8310)
  (extension §9) — для гарнитур на приёмнике; `null` без фич.

`details` не вводит новых верхнеуровневых ключей; строка `DeviceRow`
его пока не содержит (расширение §12: `details` — «нет» в
`AgentSnapshot`/`devices --json`).

## 5. Примеры (значения `[synthetic]`, где нет живого источника)

### 5.1. Камера (JSON; фикстура `devinfo-live.md`: C310, `046d:081b`)

```json
{
  "schema_version": 1,
  "source": "direct",
  "count": 1,
  "private_suppressed": true,
  "camera_audio": {
    "cameras": [
      {
        "name": "Logi C310 HD WebCam",
        "unique_id": "\\?\\usb#vid_046d&pid_081b#[synthetic]",
        "serial": null,
        "vendor_id": 1133,
        "product_id": 2075,
        "max_resolution": [1280, 720],
        "max_fps": 30,
        "usb_link": { "speed": "USB 2.0 (480 Mbps)", "super_speed_capable": false },
        "controls": [
          { "control": "brightness", "min": 0, "max": 100, "default": 50, "current": 50 }
        ]
      }
    ],
    "audio_endpoints": [
      {
        "name": "Микрофон (Realtek High Definition Audio)",
        "id": "{0.0.1.00000000}.[synthetic]",
        "kind": "microphone",
        "direction": "capture",
        "state": "active",
        "is_default": true,
        "volume_pct": 60,
        "muted": false,
        "device_path": null,
        "class": "AudioEndpoint"
      }
    ],
    "headsets": []
  },
  "devices": [
    {
      "category": "camera",
      "kind": "camera",
      "vid": "046d",
      "pid": "081b",
      "product": "Logi C310 HD WebCam",
      "serial": null,
      "transport": "uvc",
      "battery": null,
      "firmware": null,
      "features_count": 0,
      "slots": null
    }
  ]
}
```

(`product_id: 2075` = `0x081b`; `max_resolution`/`controls` —
`[synthetic]` (в `devinfo-live.md` живого C310 эти значения нет);
`unique_id`/`id` — `[synthetic]` в `details`-области; на обложке —
`camera_audio` аддитивно.)

### 5.2. Гарнитура G735 (реестр, `raw`)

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
  "slots": null
}
```

(Эталонный `id` (`DeviceRoute::Display`, контракт §3):
`raw 046d:0ad8 usage ff00:0001 (<identity>)` — `usage_id` по реестру
`headset.rs`.)

### 5.3. Пустой результат (деградация)

```json
{
  "schema_version": 1,
  "source": "direct",
  "count": 0,
  "private_suppressed": true,
  "camera_audio": {
    "cameras": [],
    "audio_endpoints": [],
    "headsets": []
  },
  "devices": []
}
```

Пустой инвентарь — успешный выход (контракт §1; `devices.rs`:
«an empty inventory is a successful run»).

## 6. Ограничения

1. **`microphones`/MMDevice в `devices[]` не попадают**:
   `devices.rs` не вызывает `list_microphones`; `DeviceKind` не имеет
   `Microphone`; вариант строки с `kind: "unknown"` или новый
   `DeviceKind` — вне v1.
2. **Гарнитура — только идентичность**: в реестре пока одна запись
   (G735); сырая гарнитура не под управлением (`managed: false`),
   `features_count: 0`, `battery: null` (`headset.rs`: «no battery,
   mute, or sidetone control until the wire protocol is worked
   out»); сырой протокол G533/G930-семейства не разобран (волна
   «Гарнитуры», `legacy-devices.md`).
3. **Windows-only**: `list_microphones`/`list_headsets` на
   macOS/Linux возвращают `[]` (`#[cfg(not(target_os = "windows"))]`);
   MMDevice/CM/DirectShow (`usb_windows`, `capture_windows`) —
   Windows-спека (`camera-audio-info.md` §6, «Что НЕ входит»:
   кросс-платформа не вводится).
4. **`AgentSnapshot` без `camera_audio`**: без волны «Инспектор»
   `details` и `camera_audio` в `AgentSnapshot` не входят
   (расширение §12); v1 формы откладывает `DeviceRoute::Display`-маршруты
   и `slots`.
5. **Приватность сильнее полей**: `unique_id`/`id`/`device_path`
   скрываются по `SerialPolicy` (контракт §4); фикстуры — только
   `privacy_domain: synthetic_test_identity` (`fixtures-replay.md`
   §1.1).
6. **Запрет записи**: спека — только чтение (`GET`-методы
   `IAudioEndpointVolume`, `ControlRange`); `Set*` и
   `IAudioClient::Initialize` не вызываются (`camera-audio-info.md` §1).
7. **Гарнитура на приёмнике ≠ гарнитура-донгл**: `equad`-слот
   (`paired`,   `details.audio`) и сырой `standalone` (`raw`,
   `details.headset`) — разные строки; спека их не смешивает.
8. **`camera_audio` на обложке — аддитивно**: обещание одно,
   владелец один (§1); дублирующий ввод полей в эту спеку не
   вносится.

## 7. Материальная основа

- `crates/openlogi-cli/src/cmd/devices.rs` (строки, обложка, `SerialPolicy`)
- `crates/openlogi-camera/src/{lib,uvc_windows,usb_windows,capture_windows,inventory,controls,com_windows}.rs`
- `crates/openlogi-device-registry/src/headset.rs` (`GAMING_HEADSETS`)
- `crates/openlogi-core/src/device.rs` (`DeviceKind`)
- `crates/openlogi-ipc/src/ipc.rs` (`AgentSnapshot`: `camera_active`)
- `docs/specs/devinfo-contract.md` §1, §4, §5, §7
- `docs/specs/devinfo-extension.md` §1, §4, §7, §8, §9, §11, §12
- `docs/specs/camera-audio-info.md` §1, §2, §5, §6
- `docs/reports/devinfo-live.md` (живые C310, `source: direct`)
- `fixtures/devices/`, `fixtures/raw-hid/g710-001/` (синтетические
  ключи)