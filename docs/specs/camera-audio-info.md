# Сбор информации: вебки, микрофоны, гарнитуры на Windows (WMI / SetupAPI / MMDevice)

WP11 (72-часовой план, волна 11, задача «camera-audio-spec»). Статус:
**спецификация** — код не менялся, сборка/тесты не выполнялись (документ).

Цель: read-only сбор сведений о подключённых вебкамерах, микрофонах и
гарнитурах на Windows через системные API (SetupAPI/CM, WMI, MMDevice)
и представление их в JSON. Формы наследуют `docs/specs/devinfo-contract.md`
(обложка, `SerialPolicy`, коды ошибок) и `docs/specs/devinfo-extension.md`
(объект `details` в `data.devices[]`); здесь вводятся только поля
сборa аудио/видео-периферии, верхнеуровневый `data` не трогаем.

## 0. Что уже есть в дереве (28.12.2026, `GEARPORT-CODE-MAP.md`)

- `crates/gearport-camera/` — обнаружение UVC-камер и управление:
  - `uvc_windows.rs` — перебор видео-входов через DirectShow
    (`CLSID_SystemDeviceEnum` → `CLSID_VideoInputDeviceCategory`),
    разбор `vid_xxxx&pid_xxxx&…<SERIAL>…` из пути устройства
    (`usb_serial_from_device_path`), `Camera::unique_id` = путь
    DirectShow;
  - `usb_windows.rs` — путь к USB-лину через Config Manager
    (`CM_Locate_DevNodeW`, `CM_Get_Parent`, `CM_Get_Device_IDW`,
    `CM_DRP_ADDRESS`) и
    `IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX{_V2}` — скорость
    и SuperSpeed-возможности;
  - `capture_windows.rs` — Media Foundation (`MFEnumDeviceSources`,
    `MFCreateSourceReaderFromMediaSource`), форматы (`mf_formats.rs`);
  - `controls.rs` — `CameraState` (контролы + авто) через
    `IAMVideoProcAmp`/`IAMCameraControl`.
- `crates/gearport-device-registry/src/headset.rs` — `GAMING_HEADSETS`
  (пока только G735, `046d:0ad8`, `0xff00:0x0001`),
  `GAMING_HEADSET_DRIVER_ID = "logitech-gaming-headset"`;
  идентичность без управления (сырой протокол не разобран).
- `crates/gearport-device-registry/src/camera.rs` — реестр безымянных
  камер, `PanTilt`.
- Аудио-фичи гарнитур: `gearport-core/src/hid/sidetone.rs`
  (`SidetoneLevel` 0..=100, чистые данные), запись через
  `gearport-device::write::sidetone`; UI — `gearport-desktop/src/features/audio.rs`
  (сайдтон-слайдер); `tray_model.controls.sidetone: bool`.
- Зона `gearport-audio` в `GEARPORT-CODE-MAP.md` §5 помечена
  «частично (фичи есть, UI нет)»; крейта `gearport-audio` нет.

Вывод: камера-информация на Windows уже собиралась (DirectShow + CM);
аудио-периферия (микрофоны, гарнитуры на системном уровне) не собиралась
нигде. Спека ниже фиксирует, что и как добавлять, без нового крейта.

## 1. Источники Windows (read-only)

| API | Что даёт | Где применимо |
|---|---|---|
| SetupAPI / Config Manager (`CM_*`) | Идентификаторы узлов, `DEVPKEY`-свойства (VendorID, ProductID, serial, ContainerId), состояние узла (`CM_Get_DevNode_Status`), скорость USB (`IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX{_V2}`) | Камеры (уже в `usb_windows.rs`), гарнитуры/USB-аудио |
| WMI (`Win32_PnPEntity`, `Win32_SoundDevice`, `Win32_PnPSignedDriver`) | Понятные `Name`, `PNPClass`, `Status`, `Service`, подписанность драйвера | Человекочитаемые имена, класс `SoundDevice`; `PnPEntity` — всё подряд |
| MMDevice (Core Audio, `IMMDeviceEnumerator`) | Точки render/capture, `IAudioEndpointVolume` (громкость/мут), `ID`/`State`/`DataFlow` | Микрофоны: `eDataFlow=capture`; гарнитуры: `eDataFlow=render` + `capture` |

Правила:

- Все три API — **чтение**; ни `IAudioEndpointVolume::SetMasterVolume`,
  ни `Set*` любого `IAMVideoProcAmp`, ни `IAudioClient::Initialize`
  не вызываются.
- WMI — `IWbemServices::ExecQuery` без прав администратора; ошибка
  WMI (`0x80041002` и др.) не роняет модуль, а помечает поле
  `wmi_unavailable: true`.
- MMDevice — только `EnumAudioEndpoints` (`eRender`, `eCapture`) и
  `GET`-методы `IAudioEndpointVolume` (`GetMasterVolumeLevelScalar`,
  `GetMute`); открытие потока (`IAudioClient::Initialize`) — нет.
- `ComApartment` (уже `com_windows.rs`) — единственная точка входа
  в COM; MMDevice/WMI идут из него же.

## 2. Поля JSON (предложение)

Формы наследуют `devinfo-contract.md` §1–3 (обложка
`schema_version`/`ok`/`data`, `ApiError`). Новое — объект
`data.camera_audio`; в целевом `devices[]` те же сведения живут
в `details.camera_audio` (аддитивно, как `devinfo-extension.md` §1):

```json
{
  "schema_version": 1,
  "ok": true,
  "data": {
    "camera_audio": {
      "wmi_unavailable": false,
      "mmdevice_unavailable": false,
      "cameras": [
        {
          "name": "Logitech StreamCam",
          "unique_id": "\\\\?\\usb#vid_046d&pid_0893#…",
          "vendor_id": 1133,
          "product_id": 2195,
          "max_resolution": [1920, 1080],
          "max_fps": 30,
          "usb_link": { "speed": "USB 2.0 (480 Mbps)", "super_speed_capable": false },
          "controls": [
            { "control": "Brightness", "min": 0, "max": 100, "default": 50, "current": 50 }
          ]
        }
      ],
      "audio_endpoints": [
        {
          "name": "Микрофон (Realtek High Definition Audio)",
          "id": "{0.0.1.00000000}.{…}",
          "kind": "microphone",
          "direction": "capture",
          "state": "active",
          "is_default": true,
          "volume_pct": 60,
          "muted": false,
          "device_path": "HDAUDIO\\FUNC_01&VEN_10EC…",
          "class": "AudioEndpoint"
        }
      ],
      "headsets": [
        {
          "name": "G735 Gaming Headset",
          "driver_id": "logitech-gaming-headset",
          "vendor_id": 1133,
          "product_id": 2776,
          "managed": false
        }
      ]
    }
  }
}
```

Описание полей:

- `cameras[]` — из `gearport-camera` напрямую:
  - `name`/`unique_id`/`vendor_id`/`product_id`/`max_resolution`/
    `max_fps` — поля `Camera` (`gearport-camera/src/lib.rs`,
    `Serialize`);
  - `usb_link` — `UsbLink` + `UsbSpeed` (`usb_link.rs`), если
    `usb_windows::observe_links` нашёл линк, иначе `null`;
  - `controls` — `read_camera_state` (`uvc_windows::read_camera_state`,
    `ControlRange`), только чтение, `current` без записи;
  - `serial` — **скрыт** по `SerialPolicy` (дефолт `null` +
    `private_suppressed: true`).
- `audio_endpoints[]` — из MMDevice:
  - `direction`: `"capture"` (микрофон) / `"render"` (динамика);
    `kind`: `"microphone"` / `"headset"` / `"speaker"` — по наличию
    обеих `DATAFLOW` у одного `device_path` (гарнитура) или по
    классу из CM;
  - `state`: `"active"` / `"disabled"` / `"notpresent"` — из
    `IMMDevice`/`DEVICE_STATE`;
  - `volume_pct`/`muted` — `IAudioEndpointVolume`
    (`GetMasterVolumeLevelScalar` × 100 → `u8` 0..=100, `GetMute`);
  - `is_default` — сравнение `ID` с
    `GetDefaultAudioEndpoint(eRender/eCapture)`;
  - `id` — строка `IMMDevice::GetId` (в JSON не отдаётся наружу как
    есть, если содержит серийник — см. §3).
- `headsets[]` — из `gearport-device-registry::headset`
  (`GAMING_HEADSETS`, `GAMING_HEADSET_DRIVER_ID`), плюс `device_path`
  из CM; `managed: false`, пока нет сырого протокола гарнитуры.

Имена полей — `lowercase` (как `DeviceKind`/`DeviceRow`,
`rename_all = "lowercase"` в `device.rs`); перечни — пустые массивы,
не `null` (правило контракта: перечни в `data` не бывают `null`).

## 3. Приватность

- `serial`, `unique_id` (путь с `SERIAL`-частью), `device_path` —
  под `SerialPolicy` (`devinfo-contract.md` §4): по умолчанию
  `null`, в обложке `private_suppressed: true`.
- `name` (человекочитаемое) — можно и нужно; это не PII.
  `ContainerId` без необходимости не выводить.
- WMI-свойства (`Manufacturer`) — только для внутреннего
  решения «Logitech или нет», в JSON не включать.
- Фикстуры: `privacy_domain: synthetic_test_identity`
  (`fixtures-replay.md` §1.1); реальные серийники трасса не проходит.

## 4. Ошибки и деградация

- Ошибки — в форме `ApiError` (`devinfo-contract.md` §5): `code` —
  строчные. Сбой одного источника не делает `ok: false`:
  недоступный WMI/MMDevice — пустые секции +
  `wmi_unavailable`/`mmdevice_unavailable: true`.
- `Camera::unique_id` (путь DirectShow) меняется при переносе в
  другой порт; `serial_number` / `config_key` (`camera:046d:0893:…`)
  — стабильные ключи; JSON берёт стабильный ключ из `config_key`.

## 5. Риски

1. **MMDevice**: чтение `IAudioEndpointVolume` поток не инициирует,
   но `IAudioClient::Initialize` со `SHAREMODE_SHARED` может стартовать
   захват — спека запрещает `Initialize`; только `GET` громкости.
2. **WMI-зависимость**: службы `Winmgmt`/`RpcSs` могут быть
   остановлены; `ExecQuery` — с таймаутом 2–5 с (по образцу CM в
   `usb_windows`), без блокировки UI-потока.
3. **DirectShow-фильтры**: перечисление `VideoInputDeviceCategory`
   строит фильтр-граф и может подвиснуть на кривом драйвере —
   митигация уже в `usb_windows` (таймауты, `ComApartment`).
4. **Гарнитуры Logitech** (`headset.rs`): идентичность есть,
   сырой протокол G533/G735/G930 не разобран — `managed: false`,
   без чтения/записи; спека не обещает контролей.
5. **Несколько узлов на устройство**: одна гарнитура = `render` +
   `capture` точки (два `ID`); дедупликация по `ContainerId`/
   `device_path` (CM), перечисление без скрытия.
6. **Windows N/Server**: без Media Feature Pack `MFEnumDeviceSources`
   недоступен; `cameras` тогда — пустой массив, без ошибки.
7. **Скорость**: WMI и MMDevice-перебор медленнее DirectShow;
   запуск вне UI-потока (по образцу `runtime.rs`), результат в
   `AgentSnapshot`.

## 6. Что НЕ входит в спеку

- Запись `SidetoneLevel` (`0x8300`) — за пределами: это существующий
  `gearport-device::write::sidetone`, не сборщик.
- HD-audio регистры (`HdaCtrl`), `KSPROPERTY_*` — только если волна
  «гарнитуры» решит лезть в контролы Logitech.
- Фоновый сбор/телеметрия — нет; только по запросу (`devices --json`
  / `api devices`).
- macOS/Linux — спека только про Windows; кросс-платформа не вводится.

## 7. Куда код (предложение)

Новый крейт не начинать (пока); зона `gearport-audio` из
`GEARPORT-CODE-MAP.md` §5 остаётся «частично». Для v1:

- `gearport-camera::enumerate` — уже есть; `usb_link` — `usb_windows`;
- `gearport-agent-core`/`gearport-agent` — точка сборки
  `camera_audio` (агент владеет I/O, десктоп — чистый IPC-клиент,
  `gearport-desktop/AGENTS.md`);
- `gearport-cli::devices` — поле `details.camera_audio`
  (аддитивно, как `devinfo-extension.md` §1);
- фикстура `fixtures/devices/…` — синтетические `ID`/`serial`
  (`privacy_domain: synthetic_test_identity`).

## 8. Материальная основа

- `crates/gearport-camera/src/{lib,uvc_windows,usb_windows,mf_formats,capture_windows,controls,com_windows}.rs`
- `crates/gearport-device-registry/src/{headset,camera}.rs`
- `crates/gearport-core/src/hid/sidetone.rs`
- `crates/gearport-desktop/src/features/audio.rs`
- `docs/specs/devinfo-contract.md` §1–5
- `docs/specs/devinfo-extension.md` §1
- `docs/GEARPORT-CODE-MAP.md` §5, §5.1
