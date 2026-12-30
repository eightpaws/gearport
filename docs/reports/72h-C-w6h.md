# Отчёт WP2 (72h-C-w6h): спека расширенного инспектора

Дата: 28.12.2026. Ветка: `wave10/w6`, worktree `D:\work\gearport-wt\w6`.

## Что сделано

Написан `docs/specs/devinfo-extension.md` - спецификация расширенного
инспектора устройств (волна WP2 «Инспектор»), аддитивное расширение
`docs/specs/devinfo-contract.md`. Код не менялся.

Содержание (12 разделов):

1. границы расширения: `data.devices[].details` (объект или `null`),
   новые верхнеуровневые ключи `data` не вводятся; правила
   наследуются из контракта (обложка, `SerialPolicy`, коды ошибок);
2. прошивка: 0x0003 `getFwInfo` (`DeviceEntityFirmwareInfo`:
   префикс, номер/ревизия/билд, `active`, 7 байт
   `transportSpecific`) - форма `firmware.entities[]`;
   `0x0130` в форке `gearport-hidpp` не реализован (контракт §7);
3. батарея: `details.battery` - `0x1004` + `attention()` (≤20%/≤10%),
   `voltage_mv` (`0x1001`), `rechargeable`, `source` (0x1004/0x1000/
   0x1001); расширенные байты `0x1004` - только сырые;
4. серийники: источники `serial_number` по категориям (paired/
   standalone/camera/receiver), `details.serial` под `SerialPolicy`,
   `private_suppressed`;
5. ресивер: `details.receiver` - бренд, протокол, `pairing_slots`,
   `slots_used`; `unique_id` - только в `id` строки (контракт §3);
6. каналы: `details.transport` (live/claimed), `details.hosts` -
   0x1815 `HostsInfo` (`EasySwitchSlot`/`HostConnection`/`HostOsKind`),
   0x1814 `ChangeHost`; `WirelessDeviceStatus` (ID `0x1d4b`) -
   только `online`;
7. гарнитуры: реестр `G735` (`046d:0ad8`, `0xff00:0x0001`),
   `driver_id = "logitech-gaming-headset"`, идентичность без
   управления (сырой протокол не разобран); `details.headset`;
8. камеры: `Camera` (UVC), `controls[]` (15 контролов + авто),
   `usb_link`, `authorization`, `in_use`, `camera_active`;
9. аудио: 0x8300 сайдтон (`0..=100`, эхо), 0x8310 эквалайзер
   (`effective_range`), `mic_noise_reduction`;
10. итоговые примеры: G502 X (фикстура), G735, G710+ (`046d:c24d`,
    после волны «G710»), C310; формы - как в `devices.rs` сегодня;
11. правила совместимости (аддитивность, порядок строк, фикстуры);
12. сводка «есть/нет» (28.12.2026) по `GEARPORT-CODE-MAP.md` §5.1 и
    коду крейтов.

## Чем проверено

- Все пути/символы в спеке сверены с деревом: `devices.rs`
  (`DeviceRow`, `SerialPolicy`, обложка), `device.rs` (`BatteryInfo::
  attention`, `DeviceModelInfo`), `gearport-hidpp` (ID фич: 0x0003,
  0x1000, 0x1001, 0x1004, 0x1814, 0x1815, 0x1d4b, 0x8300, 0x8310),
  `easy_switch.rs` (`HostConnection`, `HostOsKind`), реестры
  `receiver`/`headset` (14 записей, `G735`), `gearport-camera`
  (`Camera`, `UsbSpeed`, `CameraAuthorization`), `ipc.rs`
  (`AgentSnapshot`, `AgentStatus`), `GEARPORT-CODE-MAP.md` §5.1.
- Ошибки черновика исправлены до записи: `WirelessDeviceStatus`
  указан с ID `0x1d4b` (не 0x1815), обложка примера - фактическая
  (`schema_version|source|count|private_suppressed|devices`), синтетические
  значения помечены `[synthetic]`.
- Фикстуры (G502 X: `4F4C5201`, `0x409f`, 69 %, `features_count: 6`)
  и живой вывод (`devinfo-live.md`) - источник примеров §10.
- Код не менялся; сборка/тесты не требовались (документ).

## Изменённые файлы

- `docs/specs/devinfo-extension.md` (новый, ~26 КБ)
- `docs/reports/72h-C-w6h.md` (этот отчёт, новый)

## Ограничения

- Реализация не входила в задачу: `AgentSnapshot` не несёт версии
  прошивки, слотов ресивера, слотов хостов - поля `details`
  появятся в волне «Инспектор» (сводка §12 спеки).
- G710+ (`046d:c24d`) в текущем коде не распознаётся; пример §10.1.0
  описывает форму **после** волны «G710» (`usage_id` не финален до
  захвата, `g710-protocol.md` §3, §7).
- Имя бина - `gearport`; `gearport` - целевое имя (волна
  «Переименование» не начата).