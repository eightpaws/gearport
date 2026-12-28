# 72h-C-w9c: спека `docs/specs/vendor-autoinstall-block.md` (WP14)

Дата: 28.12.2026. Ветка: `wave14/w9`, worktree `D:\work\gearport-wt\w9`.
Зона: `docs/specs/vendor-autoinstall-block.md` (новый), `docs/reports/72h-C-w9c.md`
(этот файл). Код не менялся; `D:\work\gearport\cargo-msvc.cmd` не
запускался — сборка и тесты для документационной задачи не нужны.

## Что сделано

Новая спека: как Gearport после установки мешает автоустановке софта
производителя (Logitech G HUB / Logi Options+ / LGS), не ломая
само железо. Структура — 14 разделов:

- §0-§2: рамка и карта из четырёх каналов автоустановки:
  WU-драйверы, Device Metadata, DeviceInstall, PnP-гонка.
  Ключевой принцип: «блокируется софт производителя, а не
  устройство» — инбоксовый HID-класс Windows
  (`openlogi-hid`, `transport/windows.rs`) трогать нельзя.
- §3: `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate`,
  `ExcludeWUDriversInQualityUpdate=1`; `SearchOrderConfig`
  («Do not search Windows Update») — с оговоркой, что оба значения
  машинные и фиксируются на чистой ВМ.
- §4: `HKLM\SOFTWARE\Policies\Microsoft\Windows\Device Metadata`,
  `PreventDeviceMetadataFromNetwork=1` (+ MDM-эквивалент),
  зафиксированный побочный эффект (пропажа описаний у всех
  вендоров — принято осознанно).
- §5: `DenyDeviceIDs`/`DenyDeviceIDsRetroactive` — с жёстким
  запретом заносить `USB\VID_046D&PID_…` (иначе отвалится само
  устройство) и правило «в список идут только ID софта».
- §6-§7: наблюдение через уже существующий «только Logitech-узлы»
  хук + отключение вендорских служб (`LGHUBUpdaterService`,
  `LogiRegistryService`, `OptionsPlusUpdaterService`) через `Start=4`
  и чистку автозапуска; файл-файлы не удаляются.
- §8: белый список — единственный источник `LOGITECH_VENDOR_ID` из
  `openlogi-device-registry` (ссылка на `vendor-modularity.md` о
  дублях); блокировка не трогает маршрутизацию `DeviceRoute`.
- §9: бэкап/откат — JSON-журнал `HKCU\Software\Gearport\...`
  (по образцу существующей MSI-регистрации
  `HKCU\Software\OpenLogi`), точечный возврат EXACT-значений.
- §10: приёмочный тест на чистой ВМ (Windows 10 21H2/11): снимок
  реестра, установка, подключение `USB\VID_046D&PID_…`, проверки
  `pnputil`/`Get-Service`/`StartupApproved`/`UpdateOrchestrator`,
  перезагрузка, откат. ВМ с уже стоящим Logi-стеком — невалидный
  тест.
- §11-§13: риски (машинность политик, GPO домена), источники,
  чек-лист имплементации.

## Чем проверено

- Факты репозитория сверены по дереву: `LOGITECH_VENDOR_ID = 0x046d`
  (`openlogi-device-registry/src/lib.rs:22`), MSI-регистрация
  (`openlogi-desktop/src/platform/installation/windows.rs:14-18`),
  HKCU-автозапуск агента (`openlogi-agent/src/autostart/windows.rs`),
  хук «только Logitech-узлы» (`DECISIONS.md`, 2026-11).
- `git grep "PreventDeviceMetadataFromNetwork|DenyDeviceIDs|SearchOrderConfig|ExcludeWUDrivers"`
  — 0 совпадений: в спеке зафиксировано, что политик в репозитории
  сейчас нет, и это контракт на будущую волну.
- Имена вендорских служб и реестровые значения — по открытым
  источникам (Microsoft MDM/DeviceInstallation, CIS-аудиты,
  woshub), перечислены в §12; финальная правда — чистая ВМ (§10),
  в спеке это помечено явно.

## Откат

`git revert` коммита `wave14: vendor-autoinstall-spec` — затрагивает
только `docs/specs/vendor-autoinstall-block.md` и этот отчёт.