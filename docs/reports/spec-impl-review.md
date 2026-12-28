# Ревью: реализуемость спеков `camera-audio-info.md` и `vendor-modularity.md`

Дата: 28.12.2026. Ветка: `wave13/w7`. Область: `docs/specs/*`
против кода `crates/openlogi-camera`, `openlogi-device(-registry)`,
`openlogi-core`, `openlogi-hid`, `openlogi-hook`, `openlogi-ipc`,
`docs/GEARPORT-CODE-MAP.md`.

Метод: `git grep` и чтение кода по дереву. Код не менялся; сборка и
тесты не запускались (задача — только документ; спеки декларируют
«код не менялся» — это соответствует дереву). Номера строк ниже —
по текущему дереву ветки, проверены `git grep`-ом на дату обзора.

## 0. Вердикт

Обе спеки по факту достоверны и реализуемы; блокирующих
противоречий с кодом нет. Кратко:

- у `camera-audio-info`: источники `usb_link`/`usb_serial` и
  `enumerate` без Logitech-фильтра — `pub(crate)`/не оперещены
  публично; ключ `config_key` содержит серийник; раздел
  `AgentSnapshot`/`devices[]` (как `camera_audio` едет по проволу) —
  не описан; ссылка на `AGENTS.md` про «сериализуемые структуры в
  `openlogi-core/src/ipc.rs`» в текущем дереве не подтверждается —
  там правило «версионировано и append-only» + `openlogi-ipc/AGENTS.md`;
- у `vendor-modularity`: три номера строк уехали (`gearport-legacy:40 →
  :62`, `hid_only.rs:129 → :131`, `cli/devices.rs:308 → :366`);
  «три объявления `LOGITECH_VENDOR_ID`» = 2 литерала + 1
  каст-реэкспорт.

Всё перечислено в §4; ни одно из расхождений не требует
переписывания спек.

## 1. `camera-audio-info.md`

### 1.1. Факты, подтверждённые деревом

| Тезис (спека) | Факт в дереве | Статус |
|---|---|---|
| `uvc_windows.rs`: перебор видео-входов через `CLSID_SystemDeviceEnum` → `CLSID_VideoInputDeviceCategory` | `uvc_windows.rs:40,42` — те же CLSID; `Device::open(&com, unique_id)` | OK |
| `usb_serial_from_device_path` разбирает `<SERIAL>` из пути устройства (`vid_xxxx&pid_xxxx&…#<SERIAL>#…`) | `uvc_windows.rs:479`, `pub(crate)`; суть: 3-й сегмент `#`-пути, отбрасывая значения с `&` | OK (см. 1.2 п. 1) |
| `Camera::unique_id` = путь DirectShow; может меняться при переносе в другой порт | `lib.rs:282-286` (документация поля и `Camera`) | OK |
| `usb_windows.rs`: `CM_Locate_DevNodeW`, `CM_Get_Parent`, `CM_Get_Device_IDW`, `CM_DRP_ADDRESS`, `IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX{_V2}` | `usb_windows.rs:108-116, 170-196, 218, 307-326` | OK |
| `capture_windows.rs`: `MFEnumDeviceSources`, `MFCreateSourceReaderFromMediaSource`, форматы | `capture_windows.rs:46, 521, 599-621`; форматы — `mf_formats.rs` | OK |
| `controls.rs`: `CameraState` (контролы + авто), `ControlRange` (мин/макс/деф/текущ) | `controls.rs:129-144`; `IAMVideoProcAmp`/`IAMCameraControl` живёт в `uvc_windows.rs:28, 276-277` | OK |
| `ComApartment` — точка входа в COM | `com_windows.rs:38`, `pub(crate)` | OK |
| `usb_link.rs`: `UsbSpeed` (включая `Super`), `UsbLink`, `usb_link(unique_id)` | `usb_link.rs:26, 70, 171`; реэкспорт `lib.rs:48` | OK |
| `device-registry/src/headset.rs`: `GAMING_HEADSETS` (пока G735, `046d:0ad8`, `0xff00:0x0001`), `GAMING_HEADSET_DRIVER_ID = "logitech-gaming-headset"` | `headset.rs:14, 55, 60` — G735 один; `046d:0ad8` + `0xff00:0x0001` = одна точка (комментарий `:57` объясняет); драйвер-ID совпадает | OK |
| `device-registry/src/camera.rs`: реестр безымянных камер, `PanTilt` | `camera.rs:55` (`find_unnamed_camera`), `:80, 88`; `PanTilt` реэкспорт `camera/lib.rs:39` | OK |
| `openlogi-core/src/hid/sidetone.rs`: `SidetoneLevel` 0..=100, чистые данные | `sidetone.rs:16-34` (`RAW_MAX: u8 = 100`, `struct SidetoneLevel(u8)`) | OK |
| Запись: `openlogi-device::write::sidetone` | `device/src/serde_bins.rs:158` (`0x8300`, `0x5200`, `0x06`, `0x01`) | OK |
| UI: `openlogi-desktop/src/features/audio.rs` (сайдтон-слайдер) | `AudioPanel` подключён: `app.rs:21`, `detail.rs:29`, `app_assets.rs:61` | OK |
| `tray_model.controls.sidetone: bool` | `agent/src/tray_model.rs:578` (`sidetone: capabilities.sidetone`) + `tray_model/controls.rs:52, 71`; `DeviceRow.controls` (`tray_model.rs:182`); `Capabilities.sidetone` (`core/src/device.rs:230, 305`) по `0x8300` | OK |
| Зона `gearport-audio` в `GEARPORT-CODE-MAP.md` §5 «частично (фичи есть, UI нет)» | `GEARPORT-CODE-MAP.md:180` — ровно эта строка | OK (но UI частично есть — 1.2 п. 6) |
| Крейта `gearport-audio` нет | в `crates/`: `gearport-legacy`, `gearport-migrate`, `gearport-qa` | OK |
| MMDevice/WMI/WBEM/`IAudioEndpointVolume`/`IAudioClient` в дереве нет — спека вводит впервые | `git grep -i "IMMDevice\|MMDevice\|WBEM\|IAudioEndpointVolume\|IAudioClient" -- crates` — 0 совпадений | OK |
| `camera_audio` в контракте/коде нет — спека вводит впервые | `git grep camera_audio` — 0; в `openlogi-ipc` есть только `camera_active` (`ipc.rs:332`) | OK |

### 1.2. Пробелы (закрыть до волны реализации)

1. **`usb_link` и `usb_serial_*` — фактически приватные.**
   `usb_windows.rs:95` — `pub(crate) use hub::observe_links`,
   `:140` — `pub(crate) fn observe_links`; `uvc_macos.rs:23` — то же;
   `uvc_windows.rs:479` — `pub(crate) usb_serial_from_device_path`.
   `enumerate()` в `uvc_windows` — `pub` (объявление `:114`), но сам
   `mod uvc_windows` (`lib.rs:88`) приватный и в `pub use`
   (`lib.rs:90-92`) не входит. Из `agent-core` ни `observe_links`,
   ни `usb_serial_from_device_path`, ни `uvc_windows::enumerate`
   недостижимы. Публичный `usb_link(unique_id)` есть
   (`usb_link.rs:171`, реэкспорт `lib.rs:48`), но читает кэш,
   заполняемый `enumerate` в том же процессе. §2/§7 спеки ссылаются
   на `usb_windows::observe_links` и `usb_serial_from_device_path`
   как на источники — фактически нужен публичный эквивалент или
   фиксация `usb_link()`.

2. **`enumerate` без Logitech-фильтра не существует.** Публичный
   `enumerate_cameras()` (`lib.rs:370-376`) отдаёт только `LOGITECH_VID`;
   `enumerate_all()` (`:394+`) — приватный. Спека говорит
   «разбор/сбор» `usb_serial_from_device_path` для произвольных
   вебок; для «вебки вообще» нужна публичная точка без фильтра,
   иначе `cameras[]` — только Logitech.

3. **Ключ `config_key` включает серийник.** `config_key()`
   (`camera/src/lib.rs:309-324`): при `serial_number` —
   `camera:VVVV:PPPP:serial:<…>`, иначе `camera:VVVV:PPPP`. §2 обещает
   «JSON берёт стабильный ключ из `config_key`», а `config_key` — не
   публичный: ключ с `serial:`-частью противоречит §3 (`serial` →
   `null` + `private_suppressed: true`). Нужен либо `camera:VVVV:PPPP`
   вида, либо оговорка маскировки.

4. **`camera_audio` на проводе/`data` не описан.** Спека §2 вводит
   `data.camera_audio` и `details.camera_audio` как аддитивные панели
   (`devinfo-extension.md` §1 — `data.devices[].details`), но поле
   `details`/`schemas` в `devices[]` сейчас отсутствует: `DeviceRow`
   (`core/src/device.rs:296+`) и `AgentSnapshot`
   (`ipc/src/ipc.rs:324`) не знают о `camera_audio`. Правила
   изменения — `AGENTS.md:47-48` («версионировано и **append-only**»)
   + `openlogi-ipc/AGENTS.md` (золотые тесты `wire_format`,
   `PROTOCOL_VERSION` раз в релиз). Спека не ссылается на них и не
   фиксирует, как `camera_audio` идёт по проволу (существующий
   `serde_json::Value` или аддитивные поля).

5. **`GEARPORT-CODE-MAP.md:180` устарел относительно UI**: строка
   «частично (фичи есть, UI нет)» противоречит `features/audio.rs`
   (`AudioPanel` подключён в `app.rs:21`, `detail.rs:29`) —
   отдельная задача на карту, не правка спеки.

6. **Гарнитуры: объём `managed`/`device_path`.** `headset.rs:55-60`
   покрывает `0ad8/ff00:0001` (G735); `0xff03`-точки не включены
   (комментарий `:57`). §2 обещает `managed: false`, `device_path` из
   CM — реализуемо; уровень `managed` и объём `device_path` стоит
   зафиксировать.

7. **Приватность/сериализация `Camera`.** `Camera` деривит
   `Serialize` (`camera/src/lib.rs:278`) и отдаёт `serial_number`/
   `unique_id` как есть; `CameraControl`/`ControlRange`/`CameraState`
   без `serde` (`controls.rs:7, 128, 135`). §2 требует
   `serial` → `null`; спеке нужен явный раздел «сериализация и
   маскировка», а не перекладывание всего на `Camera::Serialize`.

## 2. `vendor-modularity.md`

### 2.1. Таблица фактов (§1) — сверка с деревом

| Тезис спеки | Факт | Статус |
|---|---|---|
| `LOGITECH_VENDOR_ID: u16 = 0x046d` — единственный источник истины: `device-registry/src/lib.rs:22` | строка 22, `pub const LOGITECH_VENDOR_ID: u16 = 0x046d` | OK |
| Реэкспорт в `core`: `core/src/hid/route.rs:22` | строка 22, `pub use openlogi_device_registry::LOGITECH_VENDOR_ID` | OK |
| Реэкспорт `LOGITECH_VID`: `camera/src/lib.rs:259` | строка 259, `pub use … as LOGITECH_VID` | OK |
| Хук: `LOGITECH_VENDOR_ID: u32` @ `hook/src/lib.rs:54` | строка 54 — каст из `openlogi_core::hid` (`as u32`), не литерал | OK* |
| Дубль в форке: `gearport-legacy/src/lib.rs:40` | **`:62`** — `pub const LOGITECH_VENDOR_ID: u16 = 0x046d` | DRIFT |
| `DeviceRoute` (`Bolt{receiver_uid, slot}`, `Unifying{…}`, `Direct{vendor_id, product_id}`, `RawHid{vendor_id, product_id, usage_page, usage_id, identity}`) @ `core/src/hid/route.rs:42` | строка 42; вариантм/полям соответствуют (`:43-82`); в том числе `From<&RawDeviceAddress> for DeviceRoute` (`route.rs:118`) | OK |
| `find_receiver(LOGITECH_VENDOR_ID, product_id)` @ `route.rs:92, 100, 108` | 92, 100, 108 (+ также 211) | OK |
| `RECEIVERS`/`ReceiverBrand`/`ReceiverProtocol`, слоты 6+6 @ `device-registry/src/receiver.rs:6-79` | `ReceiverBrand:7`; `BOLT_PAIRING_SLOTS=6:42`; `UNIFYING_PAIRING_SLOTS=6:46`; `RECEIVERS:76`; `ReceiverDescriptor::logitech` (`:60`) | OK |
| `open_route_channel`, `receiver::detect` @ `device/src/channel/route.rs:44, 70, 86` | 44 — `pub(crate)`-объявление; 70/86 — `receiver::detect(Arc::clone(&channel))`; `detect` @ `hidpp/src/receiver.rs:96` | OK |
| Фильтр «наш» в `hid_only.rs:58` | `.filter(\|node\| node.vendor_id == LOGITECH_VENDOR_ID)` | OK |
| `transport.rs:355, 396`; `hotplug.rs:40, 59` | 355 — `.filter(\|d\| d.vendor_id == LOGITECH_VENDOR_ID)`; 396 — `vendor_id == LOGITECH_VENDOR_ID`; 40/59 — `filter/any` | OK |
| `APPLE: u16 = 0x05ac` @ `hotplug.rs:77` | строка 77 (константа в `#[cfg(test)]`-модуле) | OK (тестовый) |
| Тест «чужой вендор отброшен» (Keychron `0x3434`) @ `hid_only.rs:129` | **`:131`** — `all.insert(0, node(0x3434, 0x02a1, …))` | DRIFT |
| Фильтр в `pairing` @ `pairing.rs:147, 351` | 147 — `crate::find_receiver(crate::LOGITECH_VENDOR_ID, product_id)`; 351 — `node.vendor_id == crate::LOGITECH_VENDOR_ID` | OK* |
| Фильтр в десктоп-снимке @ `desktop/src/state/devices.rs:245` | строка 245 — `if vendor_id != LOGITECH_VENDOR_ID` | OK |
| `cli/src/cmd/list.rs:232` — `openlogi_hid::LOGITECH_VENDOR_ID` | строка 232 | OK |
| `cli/src/cmd/devices.rs:308` — `0x046d` | **366** — `vid: id(openlogi_hid::LOGITECH_VENDOR_ID)`; 308 — `serial` в `paired_row` | DRIFT |
| В контракте `openlogi-ipc` слова `Vendor` нет | `git grep "Vendor" -- crates/openlogi-ipc/src` — 0 совпадений | OK |
| `0x046d` в `crates/**/*.rs` — 119 файлов | ровно 119 файлов | OK |
| `standalone_device` @ `device/src/inventory/standalone.rs:33` | строка 33 (`pub(super)`) | OK |
| `EventDevice::is_logitech`: либо VID, либо строка (`logitech`/префикс `logi `) @ `hook/src/lib.rs:98` | строки 97-105 | OK |
| `linux`-путь хука: `vendor_id != LOGITECH_VENDOR_ID` @ `hook/src/linux.rs:241` | строка 241 | OK |
| `usb_windows.rs` — фильтрация по `LOGITECH/0x046d` | `usb_windows.rs:143` — `camera.vendor_id == crate::LOGITECH_VID`; в файле `0x046d`-литерала нет | OK (с уточнением: `LOGITECH_VID` там есть — через реэкспорт `camera::LOGITECH_VID`) |
| `git grep "LOGITECH" -- openlogi-ipc/src` | 0 совпадений — спека права: `ipc` вендор-слеп | OK |

\* спека пишет `LOGITECH_VENDOR_ID: u32` и `find_receiver(0x046d, …)`
буквально; в коде это каст/`crate::LOGITECH_VENDOR_ID`, не литералы.

### 2.2. Замечания по спекам

1. **§3 п. 1 «`LOGITECH_VENDOR_ID` — единственный источник истины»**
   — реально **два** литеральных объявления (`device-registry:22`,
   `gearport-legacy:62`) плюс каст-реэкспорт `hook:54` из
   `openlogi_core::hid` (тот — реэкспорт из `device-registry`). §4 п. 1
   называет «минимум три объявления» — это 2 + реэкспорт: направление
   (перенос, не копирование) верное, формулировка требует уточнения.

2. **Три номера строк уехали**: `gearport-legacy:40 → :62`,
   `hid_only.rs:129 → :131`, `cli/devices.rs:308 → :366`.	content
   подтверждён; для спеки это не блокер (даты в шапке), но при
   правке спеки номера стоит перепроверять `git grep`-ом.

3. **§4 п. 7 («`0x046d` в 119 файлах; часть — данные тестов»)** —
   119 подтверждено; но в сам `0x046d`-литералы `%`
   `usb_serial_from_device_path`/`usb_windows` не входят: в
   `usb_windows.rs:143` — `LOGITECH_VID` (реэкспорт), `0x046d`
   литерал не встречается. Т.е. максимум из `usb_windows`
   «Logi-зависимости» — Реэкспорт; спека должна это оговорить,
   иначе «расширение» `usb_windows` под «второй вендор» лишнее.

4. **`DeviceRoute` и `LOGITECHVendorID` в `ipc/src/ipc.rs`.**
   В `openlogi-ipc` есть `DeviceRoute` (импорт из `core`,
   `ipc.rs:22`, `rpc.rs:358`), но `LOGITECH_`/`0x046d` — 0
   совпадений; спека права, что вендор-тип в контракте нет.

## 3. Общие замечания (обе спеки)

1. **Сериализация/`ipc` — правила в этом дереве.** `AGENTS.md:47-48`:
   «wire format is versioned and **append-only** — read
   `crates/openlogi-ipc/AGENTS.md`». Правил «сериализуемые структуры
   живут в `openlogi-core/src/ipc.rs`» в текущем `AGENTS.md` нет —
   проверено `git grep`; ссылки на такое правило лучше не давать.
   `camera_audio` как новое сериализуемое в `ipc/src/ipc.rs` —
   аддитивное изменение; требует золотых тестов `wire_format` и
   `PROTOCOL_VERSION` по правилам `openlogi-ipc/AGENTS.md`.

2. **Приватность — ссылки валидны.** `devinfo-contract.md`: §1
   (обложка), §2 (`data.inventory`), §3 (`devices[]`), §4 (сери
   `serial: null` + `private_suppressed: true`, `privacy_domain:
   synthetic_test_identity`), §5 (`ApiError`) — все существуют
   (`:40, 82, 124, 160, 182`). `devinfo-extension.md` §1 (объект
   `details` в `devices[]`) — есть (`:60, 72`). Спеки не
   противоречат контракту.

3. **Статус «спека, код не менялся»** — обе спеки адекватны:
   `camera_audio`/MMDevice/`gearport-audio` в дереве отсутствуют.

## 4. Список следующих задач

1. [спека, камера] `camera_audio` выводится только на `windows`;
   на `macos`/`linux` — пустой объект или `null` (сейчас §6 говорит
   это в общих чертах, а §2/§7 — молчат).
2. [спека, камера] Заменить источники `usb_link`/`usb_serial` на
   публичные (`usb_link()` `usb_link.rs:171`) или завести публичную
   обёртку: `usb_windows::observe_links` и
   `usb_serial_from_device_path` — `pub(crate)`
   (`usb_windows.rs:95, 140`; `uvc_windows.rs:479`).
3. [спека, камера] `enumerate` без Logitech-фильтра: публичный
   `enumerate_cameras()` (`lib.rs:370-376`) отдаёт только
   `046d` — фиксировать Logitech-центризм v1 или вводить публичную
   точку без фильтра.
4. [агент, ipc] `camera_audio`/`AgentSnapshot`: по правилам
   `AGENTS.md:47-48` + `openlogi-ipc/AGENTS.md` (append-only,
   золотые тесты `wire_format`, `PROTOCOL_VERSION`); решить
   `serde_json::Value`-слот или аддитивные поля.
5. [агент, контракт] `details.camera_audio` в `devices[]`: поля
   `details`/`schemas` в `DeviceRow` (`core/src/device.rs:296+`)
   сейчас нет — спеке нужен раздел о форме и `#[serde(default)]` +
   `Option`-план (как `devinfo-extension.md` §1).
6. [приватность] `config_key` (`lib.rs:309-324`) содержит
   `serial:`-часть; при `private_suppressed: true` отдавать
   `camera:VVVV:PPPP` или оговорить маскировку в спеке.
7. [карта] `GEARPORT-CODE-MAP.md:180` («частично, UI нет»)
   противоречит `features/audio.rs`/`app.rs` — UI есть; отдельный
   коммит на карту, не правка спеки.
8. [гигиена, `vendor-modularity`] обновить номера строк:
   `gearport-legacy:40 → :62`, `hid_only.rs:129 → :131`,
   `cli/devices.rs:308 → :366`; уточнить «три объявления» →
   «2 литерала + 1 каст-реэкспорт»; оговорить, что в
   `usb_windows.rs` `0x046d`-литерала нет (только `LOGITECH_VID`
   реэкспорт).
9. [гигиена, `vendor-modularity`] в §4 п. 5: «часть `0x046d` —
   данные тестов/фикстур» — подтверждено (119 файлов, включая
   тестовые), но в список «точки расширения» добавить
   `cli/devices.rs:366` (там `vid: id(openlogi_hid::LOGITECH_VENDOR_ID)`).
10. [процесс] Не доверять номерам строк в чужих спек —
    перепроверять `git grep`-ом перед правкой (этот отчёт —
    прецедент: 3 дрейфа в `vendor-modularity`).

## 5. Итог

Обе спеки достоверны и реализуемы; блокирующих противоречий нет.
`camera-audio-info`: три содержательных пробела (публичное
API `usb_link`/`usb_serial`/`enumerate`, ключ `config_key` с
серийником, раздел `AgentSnapshot`/`devices[]`), одна устаревшая
строка карты. `vendor-modularity`: три дрейфовавших номера строки
и одно уточнение (2 литерала + реэкспорт). Всё закрыто списком
§4; код не менялся, коммит — только отчёт.
