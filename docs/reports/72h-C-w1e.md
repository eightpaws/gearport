# 72h-C-w1e: read-only перечисление вебкамер, микрофонов и гарнитур

Дата: 2026-12-28. Worktree: `D:\work\gearport-wt\w1`, ветка `wave15/w1`
(HEAD `ad9b0ff2`, merge wave14). Зона: `crates/openlogi-camera/**`,
`docs/reports/72h-C-w1e.md`.

## Что сделано

Добавлен модуль `crates/openlogi-camera/src/inventory.rs` (экспортирован из
`lib.rs`) с read-only публичным API и структурами по
`docs/specs/camera-audio-info.md`:

- `list_cameras() -> Vec<CameraInfo>` - поверх существующего
  `enumerate_cameras()`: `name`, `unique_id`, `serial`, `vendor_id`,
  `product_id`, `max_resolution` (`[w, h]`), `max_fps`, `usb_link`
  (`speed` строкой `UsbSpeed::Display`, `super_speed_capable`), `controls`
  (из `read_camera_state` - только `GET`-чтение `ControlRange`, ошибка
  чтения контролов даёт `controls: []`, а не потерю камеры);
- `list_microphones() -> Vec<AudioEndpointInfo>` - MMDevice
  (`CoCreateInstance` `CLSID_MMDeviceEnumerator` -> `EnumAudioEndpoints(eCapture,
  DEVICE_STATEMASK_ALL)`), friendly name из `IPropertyStore`
  (`PKEY_Device_FriendlyName`), `device_path` из `PKEY_Device_InstanceId`,
  `state` из `IMMDevice::GetState`, `is_default` сравнением `GetId` с
  `GetDefaultAudioEndpoint(eCapture/eRender)`, `volume_pct`/`muted` из
  `IAudioEndpointVolume::GetMasterVolumeLevelScalar`/`GetMute` (только
  геттеры; `IAudioClient::Initialize` и любые `Set*` не вызываются);
- `list_headsets() -> Vec<HeadsetInfo>` - присутствующие USB-интерфейсы
  (`CM_Get_Device_Interface_ListW`, `GUID_DEVINTERFACE_USB_DEVICE`), разбор
  `vid_xxxx`/`pid_xxxx` из пути и сопоставление с
  `openlogi_device_registry::headset::GAMING_HEADSETS`
  (`GAMING_HEADSET_DRIVER_ID`, `managed: false`).

Публичные типы: `CameraInfo`, `ControlInfo`, `UsbLinkInfo`,
`AudioEndpointInfo`, `AudioDirection` (`capture|render`), `AudioKind`
(`microphone|headset|speaker`), `AudioState`
(`active|disabled|notpresent|unplugged|unknown`), `HeadsetInfo`; все
`Serialize`, имена полей snake_case, `default` у контрола сериализуется как
`default`, перечни - массивы.

Деградация: сбой MMDevice/COM/CM или отсутствие устройств -> пустой `Vec`,
без паники и без ошибки; на не-Windows `list_microphones`/`list_headsets`
возвращают пустой список, `list_cameras` использует существующий
абстрактный backend.

## Зависимости

Новый крейт не добавлялся. В `crates/openlogi-camera/Cargo.toml`:
- включены фичи уже используемого `windows 0.61`:
  `Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`,
  `Win32_Devices_FunctionDiscovery`, `Win32_UI_Shell_PropertiesSystem`;
- `serde_json` добавлен только в `[dev-dependencies]` (уже в workspace)
  для проверки сериализации; `Cargo.lock` обновлён.

## Приватность

`unique_id`, `serial`, `device_path` возвращаются сырыми полями; подавление
для JSON остаётся за `SerialPolicy` вызывающей стороны (`devinfo-contract.md`
§4). `ContainerId` и WMI-свойства не читаются. WMI в этой задаче не
подключался: `wmi_unavailable` в структурах не заводился, человекочитаемые
имена берутся из `IPropertyStore` MMDevice, класс - `AudioEndpoint`.

## Тесты и проверки

Команды из worktree `w1` через `D:\work\gearport\cargo-msvc.cmd` с
`--manifest-path D:/work/gearport-wt/w1/Cargo.toml`:

| Команда | Результат |
|---|---|
| `cargo test -p openlogi-camera` | 80 passed, 0 failed (0 ignored), doc-tests 0 |
| `cargo clippy -p openlogi-camera --all-targets -- -D warnings` | зелёный |
| `cargo fmt -p openlogi-camera` | применён |

Новые unit-тесты (8): `parses_vid_pid_from_directshow_and_pnp_paths`,
`headset_path_matches_registry_and_ignores_other_usb_devices`,
`empty_enumerations_stay_empty_lists` (пустые перечни - `[]`, не `null`),
`audio_states_map_from_device_state_bits`,
`volume_scalar_becomes_clamped_percent`,
`endpoint_kind_follows_name_then_direction`,
`endpoint_and_camera_serialize_with_spec_fields`,
`lists_do_not_panic_on_this_host` (вызовы трёх `list_*` на этом ПК не
паникуют).

## Ограничения / что осталось

- WMI (`Win32_PnPEntity`, `Win32_SoundDevice`, `Win32_PnPSignedDriver`) не
  используется; флаг `wmi_unavailable` появится вместе с точкой сборки
  `camera_audio` в агенте/CLI (`openlogi-agent-core`, `openlogi-cli::devices`).
- `kind` гарнитуры у аудио-эндпоинта определяется по имени
  (`headset`/`headphones`/`гарнитур`/`наушник`), а не по паре
  `render`+`capture` одного `device_path`; дедупликация по `ContainerId` не
  реализована.
- Wrapper-тип `CameraAudio` с `wmi_unavailable`/`mmdevice_unavailable` и
  JSON-обложка `data.camera_audio` в CLI не добавлялись - задача ограничена
  функциями перечисления и структурами в `openlogi-camera`.
- Живое перечисление на этом ПК проверено только вызовом `list_*` в тесте
  (без утверждений о непустоте: на машине может не быть устройств).
