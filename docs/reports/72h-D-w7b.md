# 72h-D-w7b: закрытие находок аудита tools/ (WP7)

Дата: 28.12.2026. Ветка: `wave8/w7`, worktree `D:\work\gearport-wt\w7`.
Зона изменения: `tools/ghub_probe.py`, `tools/lgs_probe.py`, `tools/probe_common.py`,
`tools/migrate_plan.py` (только чтение). Осознанно вне зоны:
`tools/differential_runner.py`, `tools/sandbox_apply.py`.
Основание: `docs/reports/tools-audit.md` (аудит WP7, ревизия `7a7d0cae`).

## Находки аудита и их статус

| Находка | Файл | Статус |
|---|---|---|
| Опечатка L95: `бклоба` -> `блоба` | `ghub_probe.py` | исправлено |
| Опечатка L105: `бло6` (латиница `b,l,o` + кириллица `б`) -> `блоб` | `ghub_probe.py` | исправлено |
| Остаточный риск `ensure_sandbox()` (песочница-родитель реального конфиг-каталога) | `sandbox_apply.py` | Не закрывается в этой задаче: `sandbox_apply.py` вне зоны по указанию. Риск задокументирован в аудите; пересечение песочницы с реальными конфиг-каталогами запрещено, по умолчанию песочница в `%TEMP%` |

Вердикты «чистый» для `lgs_probe.py`, `probe_common.py`, `migrate_plan.py`
перепроверены на текущем HEAD (см. ниже) — у `migrate_plan.py` с момента аудита
выросло +407 строк LGS-плана (коммит `79d26be8`), старый вердикт на него уже
не действовал.

## Что сделано

`tools/ghub_probe.py`, две строки, поведение не меняется:

- L95: комментарий `# JSON-структура бкло6а data.file` -> `# JSON-структура бло6а
  data.file` (убрана лишняя `к`, U+043A);
- L105: `"blo6 не JSON — только хэш и магические байты"` ->
  `"бло6 не JSON — только хэш и магические байты"` (в слове `бло6` были латинские
  `b,U+0062 l,U+006C o,U+006F` + кириллическая `б,U+0431`; теперь все четыре
  буквы кириллические). Значение уходит в поле `blob_note` JSON-вывода.

`lgs_probe.py` и `migrate_plan.py` не менялись: находок в них нет.

## Перепроверка находок «чистый» на текущем HEAD

- Статика: во всех четырёх файлах нет `subprocess|os.system|eval|exec|socket|
  urllib|requests|shutil.rmtree|os.remove|SetValue|...` — записей и сети нет;
  `open(...)` только для чтения (`rb`).
- `ghub_probe.py`: `file:...?mode=ro` + `PRAGMA query_only=ON`; таблицы только
  `data`/`snapshots`; BLOB — тип/длина/формат/магия 8 байт/SHA-256.
- `migrate_plan.py`: тот же `mode=ro` + `query_only`; новый LGS-блок читает
  только `LGS_SETTINGS_WHITELIST` (`current_profile_id`, `profiler.*`,
  `mainapp.autostart`, `mainwindow.lastUsedDevice`, `gameApplets[*].launch.type`),
  `mobile.service_guid` не читается; `LGS_SHIFT_STATES_OK=(1,2,3)`
  (контракт `docs/specs/migrate-contract.md` §3); вне диапазона — note, не значения.
- `lgs_probe.py`: `winreg.OpenKey(..., KEY_READ)` (HKCU/HKLM Uninstall), значения
  только из `REG_VALUE_WHITELIST`, строковые значения не печатаются.

## Живые прогоны (выполнялись, все read-only)

- `python tools/ghub_probe.py --json` — rc=0: `settings.db` (90112 B,
  SHA-256 `27329b32...`), WAL 4190072 B; ошибок нет.
- `python tools/lgs_probe.py --json` — rc=0: реестр, `settings.json`, профили.
- `python tools/migrate_plan.py --json` — rc=0: `ok=true`, зелёный план G HUB.
- `python tools/migrate_plan.py --lgs --json` — rc=0: LGS-план.
- `python tools/ghub_probe.py --db <отсутствующий> --json` — rc=0,
  `exists=false`, без падения.
- Инвариант read-only: снапшот `AppData\Local\LGHUB` (31 файл) через
  SHA-256 до и после всех четырёх прогонов — изменений, добавлений,
  удалений нет.

## Тесты

- `python -m unittest discover -s tools/tests -v` — 39/39 OK
  (17 `test_migrate_plan` + 22 `test_sandbox_apply`).
- `python -m py_compile` всех четырёх целевых файлов — OK.

## Итог

Находки аудита в зоне закрыты: две опечатки `ghub_probe.py` исправлены,
прочие файлы перепроверены и не изменены. Read-инвариант (никакой записи
в реальные конфиги) подтверждён статикой и живым прогоном с хэш-снапшотом.