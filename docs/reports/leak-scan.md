# Отчёт: сканирование на утечки

Дата: 28.12.2026. Ветка: `wave23/w9`, worktree `D:\work\gearport-wt\w9`
(основной git-каталог: `D:/work/gearport/.git/worktrees/w9`).

Метод: `git grep` по всем отслеживаемым файлам (рабочее дерево чистое,
untracked-файлов нет), плюс `grep -r` по `tools/`. Классы утечек: имя
учётки Windows, абсолютные пути пользователей, токены/ключи/пароли,
SHA-256 файлов G HUB / LGS. Код не менялся; отчёт - единственный изменённый
файл.

## 1. Имя пользователя `Greensneak` (и 8.3-форма `GREENS~1`)

26 файлов, 36 строк. Ключевые:

| Файл | Строка | Что |
|---|---|---|
| `cargo-msvc.cmd` | 4 | `PATH=C:\Users\Greensneak\.cargo\bin;%PATH%` |
| `crates/gearport-migrate/src/sandbox.rs` | 617 | комментарий с `C:\Users\GREENS~1` и `C:\Users\Greensneak` |
| `tools/ghub_probe.py` | 29 | `DEFAULT_DB = Path(r"C:\Users\Greensneak\...\LGHUB\settings.db")` |
| `tools/migrate_plan.py` | 688 | `default=Path(r"C:\Users\Greensneak\...\LGHUB\settings.db")` |
| `docs/specs/ghub-settings-schema.md` | 3, 136 | путь к `settings.db` (включая `C:/Users/Greensneak/...` через слэш) |
| `docs/specs/lgs-settings.md` | 3, 62 | «пользователь Greensneak», путь к LGS |
| `docs/reports/e2e-migrate.log` | 4, 17, 26, 42, 65, 3300 | пути `C:\Users\Greensneak\AppData\...` |
| `docs/reports/acceptance.md` | 7 | `C:\Users\Greensneak\Documents\Gearport\plan-72h.md` |
| `docs/reports/wp0-build.md` | 8-9 | `C:\Users\Greensneak\.cargo\bin`, `/c/Users/Greensneak/...` |
| `docs/reports/72h-D-w4*.md`, `72h-D-w4j.md`, `72h-B-w6.md`, `72h-B-w7.md`, `72h-C-w9d.md`, `72h-E-w4.md`, `72h-H-w7.md`, `plan-72h-review*.md`, `plan-review-local.md`, `wave5/7/15/18/19-review.md`, `demo-review.md` | 1-3 строки в каждом | пути `C:\Users\Greensneak\AppData\Local\{LGHUB,Logitech}\...` |

Всего в `docs/reports` и `docs/specs`: 24 файла; в `tools/` - 2 файла;
в коде - 2 файла (`cargo-msvc.cmd`, `sandbox.rs`).

## 2. Абсолютные пути `C:\Users\...`

Встречаются только в связке с `Greensneak` (см. п.1), в формах:
`C:\Users\Greensneak\...`, `C:/Users/Greensneak/...` (2 случая:
`docs/specs/ghub-settings-schema.md:136`, `docs/reports/tools-audit.md:112`),
8.3-форма `C:\Users\GREENS~1\...` (`docs/reports/e2e-migrate.log:4`,
`sandbox.rs:617`).

Параметризованные/маскированные упоминания (без имени) - не утечка:
`72h-H-w7.md`, `72h-final-demo.md`, `privacy-readonly-review.md`,
`tools-audit.md`, `wave11-review.md`, `scripts/demo-dry-run.cmd`
(плейсхолдеры `<имя>`/`[MASKED]`).

## 3. SHA-256 файлов G HUB / LGS

`516` строк с 64-символьными hex-хэшами в `12` файлах
(`docs/reports`, `docs/specs`), `141` уникальный хэш. Это хэши
(не содержимое) локальных файлов G HUB / LGS:

- `settings.db`, `settings.db-wal`, `settings.db-shm` G HUB
  (`72h-D-live.md:37-39`, `72h-D-w4.md:36-37`, `72h-H-w2b.md`, `72h-H-w4.md`,
  `72h-J-w6.md`, `72h-final-demo.md:409-411` и др.);
- LGS-профиль (`{09D92D75-...}.xml`, `cda36a8c...` - `72h-D-w4.md:196`,
  `72h-final-demo.md:1026+`);
- `logi.cfg` (`72h-D-w4.md:198`);
- бинарники `gearport.exe`, `openlogi-desktop.exe`
  (`72h-H-w1b.md:47-48`, `72h-H-w4b.md:42-43`);
- JSON/бота-строки `72h-C-w3g.md`, `72h-H-w2b.md` (хэши записей/файлов).

Хэши не являются секретами (это дигесты), но выдают наличие и версии
личных файлов на хосте; сами файлы репозитория не содержат.

## 4. Токены, пароли, ключи

- Реальных токенов/паролей/приватных ключей НЕ найдено: рядом с
  `[Tt]oken/password/secret/api_key/bearer` нет ни одного значения
  (только имена полей `settings.db`, плейсхолдеры CI, документация).
- `@session:review-cloud/local-eff04ea35a238feb8e2c46136f11777d796ad28e2c8a232cc9831009d2a81453`
  - `docs/reports/72h-C-w7b.md:5` - идентификатор сессии review-агента,
  не креденшал, но внутренний; низкая значимость.
- `.github/workflows/*.yml` - только имена переменных 1Password
  (`APPLE_CERTIFICATE_PASSWORD`, `CARGO_REGISTRY_TOKEN`, ...) без значений;
  `x-access-token:***` - плейсхолдер. Не утечка.
- `git config`: `upstream = AprilNEA/OpenLogi`, `origin =
  eightpaws/gearport` (публичные URL); токенов в `.git/config` нет.
- Сериалы приёмников: `serial: null` / `private_suppressed: true` во всех
  логах; `demo-dry-run.log` проверен - 0 совпадений с `Greensneak`,
  `GREENS~1`, серийниками, GUID-паттернами. Чисто.
- `/Users/`, `/home/` на Linux-хостах: не найдено.

## 5. Прочие абсолютные пути хоста

- `D:\work\...` / `D:/work/...`: единичные упоминания путей worktree
  (`README-GEARPORT.md`, `docs/GEARPORT-CODE-MAP.md`, `cargo-msvc.cmd`,
  пара строк в отчётах) - низкая значимость, имя хоста/диск не раскрывает.
- Эмейлов в `docs/reports`, `docs/specs`, `tools` - не найдено.

## 6. Рекомендации

1. Не коммитить новые файлы с `C:\Users\Greensneak\...`:
   - `tools/ghub_probe.py` и `tools/migrate_plan.py` - вместо жёсткого
     `DEFAULT_DB` использовать путь из переменной окружения
     (`LOCALAPPDATA`) или `~`-относительный;
   - `cargo-msvc.cmd` - `PATH=%USERPROFILE%\.cargo\bin;%PATH%`.
2. В `docs/` - маскировать (`C:\Users\[MASKED]\...`), как уже сделано в
   `demo-dry-run.log` и `scripts/demo-dry-run.cmd`; новые отчёты не
   вставлять живые пути учётки.
3. Для будущих отчётов с хэшами G HUB/LGS сверять, что в канал не
   попадают не только пути, но и серийники/GUID - текущая маска это
   покрывает.
4. Файлы `docs/reports/*` и `docs/specs/*` с `Greensneak` - ретроактивно
   править только по явному решению мейнтейнера (они часть истории
   волн); текущий код (`cargo-msvc.cmd`, `sandbox.rs`, `tools/*.py`)
   можно чистить без риска.

## 7. Итог

| Класс | Файлов | Строк | Значимость |
|---|---|---|---|
| `Greensneak` / `GREENS~1` / `C:\Users\...` | 26 | 36 | средняя (в т.ч. код: 2 файла) |
| `C:/Users/...` (слэш) | 2 | 2 | та же |
| 64-hex хэши (G HUB/LGS) | 12 | 516 (141 уникальных) | низкая |
| `@session:...` ID | 1 | 1 | низкая |
| Токены/пароли/ключи (значения) | 0 | 0 | - |

Утечек с реальными секретами (токены, пароли, приватные ключи, серийники)
не обнаружено.
