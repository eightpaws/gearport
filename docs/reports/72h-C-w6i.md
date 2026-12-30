# Отчёт WP11 (72h-C-w6i): спека camera-audio-info

Дата: 28.12.2026. Ветка: `wave11/w6`, worktree `D:\work\gearport-wt\w6`.

## Что сделано

Написан `docs/specs/camera-audio-info.md` — спецификация read-only
сбора информации о вебкамерах, микрофонах и гарнитурах на Windows
через системные API (WMI / SetupAPI / MMDevice) и представления
сведений в JSON. Код не менялся; сборка/тесты не выполнялись
(документ, по задаче «Код не меняй»).

Содержание (8 разделов + основания):

0. что уже есть в дереве: `gearport-camera` (DirectShow
   `CLSID_VideoInputDeviceCategory`-перебор в `uvc_windows.rs`,
   CM `IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX{,_V2}` в
   `usb_windows.rs`, MF-форматы в `mf_formats.rs`/
   `capture_windows.rs`, `controls.rs` с `IAMVideoProcAmp`/
   `IAMCameraControl`), `gearport-device-registry::headset`
   (G735, `GAMING_HEADSET_DRIVER_ID`), `gearport-core::hid::
   sidetone` (`SidetoneLevel` 0..=100), `features/audio.rs`
   (UI-слайдер сайдтона); зона `gearport-audio` в
   `GEARPORT-CODE-MAP.md` §5 — «частично», крейта нет;
1. источники: таблица API (CM_* + DEVPKEY + USB-ioctl,
   WMI `Win32_PnPEntity`/`Win32_SoundDevice`, MMDevice
   `IMMDeviceEnumerator`/`IAudioEndpointVolume`) с жёстким
   правилом: только чтение, никакого `IAudioClient::Initialize`,
   `Set*`-методов запрещены, COM — через существующий
   `ComApartment`;
2. поля JSON: объект `data.camera_audio` (в `devices[]` —
   `details.camera_audio`): `wmi_unavailable`/
   `mmdevice_unavailable`, `cameras[]` (поля `Camera` +
   `usb_link` + `controls`), `audio_endpoints[]` (`direction`
   capture/render, `state`, `volume_pct`, `muted`, `is_default`,
   `device_path`, `class`), `headsets[]` (`driver_id`,
   `managed: false`); правила: lowercase, пустые массивы, не
   `null`;
3. приватность: `serial`/`unique_id`/`device_path` под
   `SerialPolicy` (дефолт `null` + `private_suppressed: true`),
   стабильный ключ — `Camera::config_key`, фикстуры —
   `synthetic_test_identity`;
4. ошибки и деградация: сбой одного источника не делает
   `ok: false`, `ApiError` — строчные коды контракта §5;
5. риски: 7 пунктов (MMDevice/`IAudioClient`, WMI-службы и
   таймауты, зависание DirectShow на кривом драйвере,
   неразобранный сырой протокол гарнитур, дедупликация
   render+capture, Windows N без MF, скорость/UI-поток);
6. что не входит (запись сайдтона, HD-audio, телеметрия,
   не-Windows);
7. куда код: без нового крейта — агент (`gearport-agent-core`)
   как владелец I/O, CLI `devices` аддитивно, фикстуры
   синтетические.

## Материальная основа (сверено в этом дереве)

- `crates/gearport-camera/src/` — `lib.rs` (`Camera`, `Serialize`,
  `config_key`, `enumerate_cameras`), `uvc_windows.rs` (DirectShow,
  `usb_serial_from_device_path`), `usb_windows.rs` (CM_*),
  `mf_formats.rs`, `capture_windows.rs` (`MFEnumDeviceSources`),
  `controls.rs` (`CameraState`, `ControlRange`), `com_windows.rs`;
- `crates/gearport-camera/Cargo.toml` — `windows` 0.61 с
  `Win32_Devices_DeviceAndDriverInstallation`/`Usb`/`Media_DirectShow`/
  `Media_MediaFoundation`/`System_Com` (текущие зависимости уже
  покрывают CM/DSSO/MF; MMDevice/WMI — новые features);
- `crates/gearport-device-registry/src/headset.rs` — `GAMING_HEADSETS`
  (G735), `GAMING_HEADSET_DRIVER_ID = "logitech-gaming-headset"`;
- `crates/gearport-device-registry/src/camera.rs` — `PanTilt`,
  `find_unnamed_camera`;
- `crates/gearport-core/src/hid/sidetone.rs` — `SidetoneLevel`;
- `crates/gearport-desktop/src/features/audio.rs` — `AudioPanel`;
- `docs/specs/devinfo-contract.md` (обложка §1, `devices[]` §3,
  `SerialPolicy` §4, `ApiError` §5), `devinfo-extension.md` (§1
  `details`);
- `docs/GEARPORT-CODE-MAP.md` §5 (зона `gearport-audio`),
  `docs/reports/devinfo-live.md` (живое железо: C547, G502 X, C310);
- `docs/specs/fixtures-replay.md` §1.1 (`privacy_domain`).

## Чем проверено

- каждый путь/символ в спеке открыт и прочитан в этом worktree
  (камера-модули, реестр гарнитур, `devinfo-contract`, отчёты
  волн 9-10);
- спека опирается на формы, уже существующие в коде
  (`Camera::Serialize`, `ControlRange`, `DeviceKind::lowercase`),
  новые сущности вносятся только как предложение;
- JSON-пример самосогласован с контрактом (обложка, `lowercase`,
  пустые массивы);
- граница «только чтение» зафиксирована явно (запрет
  `IAudioClient::Initialize`/`Set*`) — риски §5.

## Ограничения

- спека не проверялась на живом железе (Windows-аудио-стек не
  запускался; кода нет);
- имена Windows-фич/классов WMI (`Win32_PnPEntity` и т.п.) —
  стандартные имена SDK, не сверены с заголовками в этом
  дереве (зависимости `windows` их пока не содержит);
- решение о размещении (`details.camera_audio` против
  отдельного `data.camera_audio`) за мейнтейнером; спека
  предлагает аддитивный вариант.

## Коммит

`wave11: camera-audio-spec` (отчёт + спека; файлы:
`docs/specs/camera-audio-info.md`, `docs/reports/72h-C-w6i.md`).
