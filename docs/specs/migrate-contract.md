# Контракт импорта: `gearport migrate` (WP7)

Дата: 27.12.2026. Ветка: `wave2/w6`. Основано на:
`docs/specs/ghub-settings-schema.md` (G HUB `settings.db`) и
`docs/specs/lgs-settings.md` (LGS 9.04). Код не меняется - документ задаёт
контракт для будущей команды `gearport migrate`.

## 0. Область и принципы

1. Источники импорта - ровно два, оба на Windows:
   - **G HUB**: `settings.db` (таблица `data`, одна строка, `file` = JSON-бул*),
     путь `%LOCALAPPDATA%\LGHUB\settings.db` (+ `-wal`/`-shm` рядом).
   - **LGS 9.04**: `profiles\{GUID}.xml` + `settings.json` в
     `%LOCALAPPDATA%\Logitech\Logitech Gaming Software\`.
2. детект/чтение - только чтение источников; запись - только в целевые файлы
   Gearport и бэкапы.
3. Всё, что не попало в белый список полей, НЕ читается и НЕ мигрируется
   (секция 4).
4. Миграция идемпотентна: повторный `apply` с тем же `MigrationPlan` не
   меняет ничего; откат - из бэкапа, без обращения к источнику.

## 1. Команды

Globals для всех подкоманд: `--dry-run` (ничего не писать, печатать план/действия),
`--source ghub|lgs|both` (по умолчанию `both`), `--json` (машиночитаемый вывод),
`--force-device <SERIAL>` (фильтр по серийнику; серийник не логируется -
см. секцию 5).

Дополнительные флаги только у `apply`: `--refresh` (не проверять
`--max-age`, код 4 не срабатывает) и `--force` (применять план с пустым
`items[].sha256`; факт логируется в `ApplyReport`). У `detect`/`plan`/
`verify`/`rollback` этих флагов нет.

### 1.1 `gearport migrate detect`

Инвентаризация без чтения целей:

- G HUB: наличие `settings.db` (+ `-wal`/`-shm`); чтение только заголовка
  SQLite и одной строки `data.file` для проверки JSON-структуры
  (`devices/known.knownList[]`, `profiles.profiles[]`); `user_version`,
  размер `-wal`.
- LGS: `HKLM\SOFTWARE\Logitech\Logitech Gaming Software` (`version`,
  `InstallDir`) как признак установки; существование каталога
  `%LOCALAPPDATA%\Logitech\Logitech Gaming Software\profiles\` и
  `settings.json`.
- Маркеры (только чтение, не мигрируются): `ghubDevices.json` (пересечение с
  G HUB - конфликт"), `HKCU\...\Analytics`/`AnalyticsFirstTime` (молчаливый
  режим).

Вывод: `DetectionReport` (JSON, схема в приложении A), обёрнутый в
обложку `devinfo-contract.md` §1: `{"schema_version": 1, "ok": true,
"data": {<DetectionReport>}}`. Владелец формы `data` - этот контракт;
внутри `data` остаётся `kind: "gearport-migration-detection"`. Список
источников, их версии, количество профилей/устройств, статус
`conflict_ghub_lgs` (одно и то же устройство обслуживается G HUB и LGS
одновременно -> предупреждение, пользователь должен выбрать источник).

### 1.2 `gearport migrate plan`

Читает допустимые источники, строит `MigrationPlan` (схема - секция 3):

- для каждого профиля и каждого назначения выводит парную строку
  `source_ref -> target` (текущий путь/структура LGS/G HUB -> целевая
  сущность Gearport: профиль, привязка кнопки, DPI-режим, макрос, подсветка,
  автозапуск);
- вычисляет `items[].sha256` - хэш ТЕКУЩЕГО состояния каждой цели
  (для идемпотентности); хэши исходных артефактов в план не сохраняются
  (`backup[].sha256` - хэш копии бэкапа, другой смысл);
- `--dry-run` печатает план и выходит; без флага сохраняет
  `.gearport/plans/<ts>.migration-plan.json`.

Правило разрешения конфликтов: если `detect` нашёл `conflict_ghub_lgs`,
план строится только по `--source`-выбранному источнику; при `--source both`
`plan` выходит с ошибкой и списком конфликтующих `deviceId`.

### 1.3 `gearport migrate apply`

Применяет план:

1. Проверяет, что запись плана не истекла (`plan.built_at` + `--max-age`,
   по умолчанию 24 ч; иначе требует `--refresh`).
2. Делает бэкап каждого целевого файла по адресу из `plan.backup[]`
   (секция 6), затем пишет новые файлы.
3. Печатает `ApplyReport` (форма - приложение B): `written[]`,
   `skipped[]` (нет изменения - `items[].sha256` совпал), `failed[]` с
   причинами; `failed` != 0 => код выхода 5 (§7) и частичный откат НЕ
   автоматический (только явный `rollback`).

### 1.4 `gearport migrate verify`

Сверяет результат применения с планом без чтения источников:

- для каждого `written[]` / `skipped[]`: файл существует, `sha256`
  совпадает с `items[].sha256` соответствующего `item_id`, JSON валиден
  против схемы `profile.json` целевого каталога, `deny_unknown_fields`
  проходит;
- для `plan.crosschecks`: `ghubDevices.json`-пересечение не создало
  дублей привязок; автозапуск в целевом конфиге совпадает с
  `settings.json`-ным значением;
- вывод: `VerifyReport { ok: bool, mismatches[] }` (форма - приложение
  B), ненулевой код при `ok=false` (код 6, §7).

### 1.5 `gearport migrate rollback`

Полный или выборочный откат из бэкапа (секция 6):

- `--plan <file>` - откатить по плану; `--item <n>` - один пункт;
  `--all` - все бэкапы из `.gearport/backups/`.
- Восстанавливает файл байт-в-байт из бэкапа, переписывает `plan`-статус
  в `rolled_back` (поле `status`, §3), удаляет созданные целевые файлы
  (если бэкапом был `absent`-маркер).
- После `rollback` обязателен `verify` в режиме `expect=backup-sha256`.

## 2. Источники и правила чтения

### 2.1 G HUB (`settings.db`)

- Только `data.file` из строки `_id=1`; `-wal` до 4+ МБ - открыть
  read-only, при необходимости `wal_checkpoint(TRUNCATE)` только на
  приватной копии в песочнице (секция 7).
- Допустимые пути чтения внутри JSON (белый список - секция 4):
  `devices/known.knownList[]` (`modelId`, `baseModelId`, `type`, `signature`),
  `profiles.profiles[]` (`id`, `name`, `applicationId`, `activeForApplication`,
  `assignments[].{cardId,slotId}`), `profiles/auto_switching/*`,
  скалярные поля `autostart`, `language`, `brand`.
- `serialNumber` НЕ читается и НЕ логируется (маскированный хэш для
  детекта конфликта допустим только как `serial_hash8` - первые 8 символов
  `sha256`, не как пароль).

### 2.2 LGS 9.04

- `profiles\{GUID}.xml`: `macros/` (имена, `keystroke`, `mousefunction`,
  `multikey`), `assignments` (`shiftstate`, `contextid`, `macroguid`),
  `pointers` (`reportrate`, `dpitable`, `movement`), `backlight`
  (`color`), `script` (Lua - не выполнять, переносить как данные только
  в песочнице).
- `settings.json`: `current_profile_id`, `profiler.*`, `gameApplets[*].launch.type`,
  `mainwindow.lastUsedDevice`, `mainapp.autostart`.
- HKCU не читать в `apply` (только маркеры в `detect`).

## 3. `MigrationPlan` - JSON-схема

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "required": ["schema_version", "kind", "built_at", "source", "items", "backup"],
  "properties": {
    "schema_version": { "const": 1 },
    "kind": { "const": "gearport-migration-plan" },
    "built_at": { "type": "string", "format": "date-time" },
    "source": {
      "type": "object",
      "required": ["id"],
      "properties": {
        "id": { "enum": ["ghub", "lgs"] },
        "version": { "type": "string" },
        "detected_at": { "type": "string", "format": "date-time" }
      }
    },
    "detection": { "type": "object", "description": "DetectionReport из detect" },
    "status": {
      "enum": ["applied", "rolled_back"],
      "description": "Опционально. Пишет `apply` (`applied`) и `rollback` (`rolled_back`)"
    },
    "items": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["id", "source_ref", "target", "sha256"],
        "properties": {
          "id": { "type": "string", "minLength": 1 },
          "source_ref": {
            "type": "object",
            "required": ["kind", "path"],
            "properties": {
              "kind": { "enum": ["ghub-json-path", "lgs-xml-path", "lgs-json-path"] },
              "path": { "type": "string", "description": "JSON-путь или XPath внутри артефакта" }
            }
          },
          "target": {
            "type": "object",
            "required": ["kind", "path"],
            "properties": {
              "kind": {
                "enum": ["gearport-profile", "gearport-dpi", "gearport-macro",
                         "gearport-backlight", "gearport-autostart", "gearport-binding"]
              },
              "path": { "type": "string", "description": "Целевой файл/путь в профиле Gearport" }
            }
          },
          "shift_states": {
            "type": "array", "items": { "enum": [1, 2, 3] },
            "description": "LGS: какие режимы покрыты настроением"
          },
          "sha256": { "type": "string", "pattern": "^[0-9a-f]{64}$",
                      "description": "Хэш ТЕКУЩЕГО состояния цели (для идемпотентности)" }
        }
      }
    },
    "backup": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["item_id", "path", "sha256"],
        "properties": {
          "item_id": { "type": "string" },
          "path": { "type": "string", "description": "Файл в .gearport/backups/" },
          "sha256": { "type": "string", "pattern": "^[0-9a-f]{64}$" },
          "was_absent": { "type": "boolean" }
        }
      }
    },
    "crosschecks": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["name"],
        "properties": {
          "name": { "enum": ["no-assignment-duplicates", "autostart-matches",
                             "dpi-levels-within-limit", "no-unknown-targets"] }
        }
      }
    }
  },
  "additionalProperties": false
}
```

Инвариант: пустой `items[].sha256` запрещён - план не применяется без
хэшей (или `--force`, что логируется в `ApplyReport`).

## 4. Белый список полей

Мигрируются ТОЛЬКО поля из списка. Всё остальное (см. также
`lgs-settings.md` секция 3 "Исключить") не читается даже если присутствует.

### 4.1 G HUB (`data.file`)

| Путь | Тип | Что мигрирует |
|---|---|---|
| `devices/known.knownList[].modelId` | str(16) | Идентификация устройства |
| `devices/known.knownList[].baseModelId` | str(16) | Идентификация устройства |
| `devices/known.knownList[].type` | str(5) | Класс устройства |
| `devices/known.knownList[].signature` | str(35) | Проверка родства (хэш, не секрет) |
| `profiles.profiles[].id`, `.name`, `.applicationId`, `.activeForApplication` | | Профиль |
| `profiles.profiles[].assignments[].cardId`, `.slotId` | | Привязки |
| `profiles/auto_switching/migrated`, `s_last_used_profile` | | Автопереключение |
| `autostart`, `language`, `brand` | | Скалярные поля контекста |

Запрещено к чтению/логированию: `serialNumber`, `analytics.hostId`,
`devices/known.knownList[].serialNumber`, `reportedToAnalytics`, все
`battery/*` телеметрия (не конфигурация), `applications.commands`,
`installed_integrations`, `integration_manager_settings`, `crash_reporting`,
`scanned_applications`, `marketing_emails_optin_shown`,
`dismissed_device_recommendation_id`.

### 4.2 LGS 9.04

| Путь | Что мигрирует |
|---|---|
| `profiles\{GUID}.xml` -> `macros[].name/guid/repeatmode` | Макросы |
| `... macros[].keystroke` (`key`, `modifier`) | Привязки клавиш |
| `... macros[].mousefunction` (`task`) | Манипуляции (back, dpiup, ...) |
| `... macros[].multikey` (`mousebutton`, `direction`) | Комбинации |
| `assignments[]` `shiftstate` (1/2/3), `contextid` (G1../Button1..), `original`, `backup` | Привязки по режимам |
| `pointers[].mode/reportrate` | Частота опроса |
| `pointers[].mode/dpitable` (`dpi x y enabled`, x5) | DPI-таблицы |
| `pointers[].mode/movement` (`speed`, `acceleration`) | Движение |
| `backlight[].mode color` | Подсветка |
| `script` | Lua-текст как данные (без выполнения) |
| `settings.json`: `current_profile_id`, `profiler.defaultProfile`, `profiler.lastProfile` | Активный профиль |
| `settings.json`: `gameApplets["<exe>"].launch.type` | Игра->профиль |
| `settings.json`: `mainwindow.lastUsedDevice` | Последнее устройство |
| `settings.json`: `mainapp.autostart` | Автозапуск |

Запрещено: `HKCU\Software\Logitech\**\Log\*`, `Images\**`, `Applets\**\logi.cfg`,
`C:\Program Files\Logitech Gaming Software\**`, `%APPDATA%\Logitech\**`,
`%LOCALAPPDATA%\Logitech\GHUB\**`, `mobile.service_guid` (служебное, не
мигрировать), `ghubDevices.json` (только маркер в `detect`).

Примечание: `reportrate` - имя тега в LGS XML (`pointers[].mode/reportrate`);
свойство частоты опроса во всех документах и в `capabilities`
(`devinfo-contract.md` §3) называется `report_rate` - единое написание.

### 4.3 Секреты

- В обоих источниках секретных полей НЕТ (подтверждено спеками); если новый
  источник их содержит - он НЕ добавляется в белый список без явного решения
  мейнтейнера.
- Единственные чувствительные значения (G HUB `serialNumber`,
  `analytics.hostId`) не логируются и не коммитятся; в `plan` они не
  допускается вообще. Для детекта конфликта - `serial_hash8` (первые 8
  символов `sha256`, см. §2.1): отладочный, в `plan` не используется.
- Запрещено печатать в `--json` вывод значения полей из секции 4.3 даже при
  `--force`.

## 5. Бэкап и откат

- Каталог: `.gearport/backups/<plan-id>/<n>-<basename>`, файл-маркер
  `.absent`, если целевой файл не существовал.
- Бэкап = байт-в-байт копия + запись `path`/`sha256` в `plan.backup[]`
  (`additionalProperties: false` - план не пишем поверх существующего плана).
- `verify` после `rollback` сверяет `sha256` бэкапа; восстановление
  считается успешным только при полном совпадении.
- Откат НЕ трогает источники (ни G HUB, ни LGS - они только чтение).

## 6. Песочница

- Все эксперименты над реальными файлами - в `%TEMP%\gearport-migrate-<pid>\`
  (копия `settings.db` + `-wal` + `-shm`, копия `profiles\`). В песочнице
  разрешены `wal_checkpoint(TRUNCATE)` и `PRAGMA`-правки; вне песочницы
  `settings.db` открывается строго read-only.
- `plan --dry-run` не создаёт файлов вне `.gearport/plans/` и песочницы.
- `apply` без `--dry-run` требует подтверждения пользователя, если
  `items[]` содержит `kind=gearport-macro` c `source_ref.kind=lgs-xml-path`
  и `script` присутствует (исполняемый корпус).

## 7. Ошибки и коды выхода

Реестр кодов `migrate` - владелец этот контракт; `devinfo-contract.md` §1
признаёт его как единственное исключение для обложки `0`/`1`. Число `2`
здесь означает «нет источника», а не «нет железа» (`list` в `devinfo`).

| Код | Команда | Значение |
|---|---|---|
| 0 | все | успех |
| 2 | все | нет источника / не найден `settings.db` / `profiles\` |
| 3 | `plan` | конфликт `ghub_lgs` не разрешён (`--source`) |
| 4 | `apply` | план истёк (`--max-age`; не срабатывает с `--refresh`) |
| 5 | `apply` | часть `items` упала (частичная запись, требует `rollback`) |
| 6 | `verify`, `rollback` | `sha256` не совпал (включая `ok=false` у `verify`) |

## 8. Приложение A: `DetectionReport` (обёрнут в обложку)

Печатается в обложке `devinfo-contract.md` §1: `{"schema_version": 1,
"ok": true, "data": {...}}`; внутри `data` - объект ниже (`kind` - часть
`data`, не обложки):

```json
{
  "kind": "gearport-migration-detection",
  "generated_at": "2026-12-27T00:00:00Z",
  "ghub": {
    "present": true, "settings_db": "C:/.../LGHUB/settings.db",
    "wal_bytes": 4190072, "user_version": 0,
    "profiles": 1, "known_devices": 1,
    "parse_ok": true
  },
  "lgs": {
    "present": true, "version": "9.04.49",
    "install_dir": "C:/Program Files/Logitech Gaming Software",
    "profile_files": 0, "settings_json": true
  },
  "conflict_ghub_lgs": true,
  "silent_mode_markers": { "analytics": 0, "analytics_first_time": 0 }
}
```

## 9. Приложение B: `ApplyReport` и `VerifyReport`

Печатаются с `--json` в обложке `devinfo-contract.md` §1 (`ok`/`data`);
без `--json` - текстовый вывод. `data` - объекты ниже.

`ApplyReport` (§1.3):

```json
{
  "kind": "gearport-migration-apply",
  "plan": ".gearport/plans/<ts>.migration-plan.json",
  "force_used": false,
  "written": [ { "item_id": "1", "path": "..." } ],
  "skipped": [ { "item_id": "2", "reason": "sha256_match" } ],
  "failed": [ { "item_id": "3", "reason": "..." } ]
}
```

`VerifyReport` (§1.4):

```json
{
  "kind": "gearport-migration-verify",
  "ok": true,
  "mismatches": [
    { "item_id": "1", "expected": "<sha256>", "actual": "<sha256>" }
  ]
}
```

---

Статус: контракт зафиксирован, реализация - за рамками WP7. Ни один
`gearport` бинарник не меняется; документ готов к использованию
`plan-72h` как вход для кодинг-волны.