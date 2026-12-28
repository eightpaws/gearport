# Отчёт (72h-C-w2e): `tools/vendor_autostart_audit.py`

Дата: 28.12.2026. Ветка: `wave16/w2`, worktree `D:\work\gearport-wt\w2`.
Зона: `tools/vendor_autostart_audit.py`, `tools/tests/test_vendor_autostart_audit.py`,
этот отчёт. Крейт-код, спека и чужие файлы не тронуты.

## Что сделано

Новый инструмент - read-only аудит настроек Windows против каналов
автоустановки софта производителя (контракт - `docs/specs/vendor-autoinstall-block.md`,
§3-§7):

1. **Device Metadata**: `HKLM\SOFTWARE\Policies\Microsoft\Windows\Device
   Metadata\PreventDeviceMetadataFromNetwork` (§4) - отсутствие/отличие
   от целевого `1` фиксируется как находка.
2. **WU-драйверы**: `ExcludeWUDriversInQualityUpdate` и
   `DriverSearching\SearchOrderConfig` (§3).
3. **DeviceInstall Restrictions**: `DenyDeviceIDs`,
   `DenyDeviceIDsRetroactive` (§5). Жёсткая граница спеки §5 п.1:
   HWID железа Logitech (`USB\VID_046D...`) в запрет-списке - находка
   уровня `fail` (ломает инбоксовый драйвер).
4. **Вендорские службы** (§7): `LGHUBUpdaterService`,
   `LogiRegistryService`, `OptionsPlusUpdaterService` - наличие, `Start`,
   откат EXACT-значения в рекомендациях.
5. **Автозапуск**: HKCU/HKLM `...\CurrentVersion\Run` и
   `Explorer\StartupApproved\Run`; фильтр имён/команд `logi(?!n)|ghub`
   (негативный lookahead отсекает `atlogin`-подобные ложные срабатывания).
6. **Плановые задачи**: `schtasks /query /fo CSV /v` (только чтение),
   фильтр по имени/команде.

Вывод: markdown в stdout или файл (`--markdown`), JSON (`--json`),
`--mock` - аудит фиктивных данных без обращения к хосту. Коды выхода:
0 - чисто, 1 - есть находки warn/fail, 2 - ошибка сбора.

Гарантия read-only закреплена тестами: в модуле нет примитивов записи
(`winreg.SetValue`/`DeleteKey`/`KEY_WRITE`...), `schtasks` только
`/query`, реестр только `KEY_READ`. Все команды в отчёте - текст
рекомендаций; каждая рекомендация несёт `rollback_command` и
`rollback_to` (EXACT, спека §9).

## Реальный прогон на этой машине (read-only, без записи)

`python tools/vendor_autostart_audit.py --json ... --markdown ...`
(вывод во временный каталог, в репозиторий не клался). Вердикт: `warn`:

- 5 политик §3-§5 отсутствуют (все `warn`, рекомендации с откатом);
- `LGHUBUpdaterService` (Start=2, auto) и `LogiRegistryService` (Start=3)
  - `warn`, откаты `sc config ... start= <EXACT>`;
- `OptionsPlusUpdaterService` - не установлена (`ok`);
- авторан: `LGHUB` (lghub_system_tray.exe) и `Launch LCore`
  (Logitech Gaming Software) - `warn`;
- планировщик: задач Logitech/G HUB не найдено (`ok`);
- ложное срабатывание на `YandexBrowserAutoLaunch_*` (`--atlogin`)
  отсеяно регэкспом; регресс-тест добавлен.
- 11 находок (`warn` 9, `ok` 2, `fail` 0), 3 рекомендации, ошибок 0.

## Проверка

- `python tools/tests/test_vendor_autostart_audit.py` - 21 тест, OK
  (политики: чистые/отсутствующие/отличающиеся; HWID-граница; службы
 absent/enabled/disabled/unreadable; авторан + регресс `--atlogin`;
  задачи + откат; JSON-сериализация; `--mock` через подпроцесс;
  read-only-гарантии по исходнику).
- Соседние тесты `tools/tests/` (4 файла) - OK.
- Реальный аудит на Windows 11 отработал без ошибок (`errors: []`).
- Rust-код не менялся, сборка не требовалась.

## Итог

Аудит-инструмент готов и проверен на mock- и реальных данных
(read-only). Применяемые изменения (политики, службы, авторан) -
следующая волна по спеке `vendor-autoinstall-block.md` с бэкапом/откатом
по §9; этот инструмент - её диагностика.