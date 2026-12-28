# Финальный скан утечек — 28.12.2026

Ветка: `wave29/w7`, HEAD `55c981aa`. Метод: `rg`/`git grep` по рабочему
дерева (исключая `target/`, `.git`), `git log -S` для истории коммитов.
Код не менялся; единственный новый файл — этот отчёт. Значения секретов
ниже маскируются (префикс…суффикс), пути и имена хоста — как есть.

## 1. Имя пользователя `Greensneak` (и 8.3-форма `GREENS~1`)

Всего 62 строки в 31 файле.

Код и инструменты (4 файла):

| Файл | Строки | Что |
|---|---|---|
| `cargo-msvc.cmd` | 4 | `PATH=C:\Users\Greensneak\.cargo\bin;%PATH%` |
| `crates/gearport-migrate/src/sandbox.rs` | 617 | комментарий: `C:\Users\GREENS~1` и `C:\Users\Greensneak` |
| `tools/ghub_probe.py` | 29 | `DEFAULT_DB = …LGHUB\settings.db` |
| `tools/migrate_plan.py` | 688 | `default=…LGHUB\settings.db` |

Спеки (2 файла):

| Файл | Строки |
|---|---|
| `docs/specs/ghub-settings-schema.md` | 3, 136 (слэш-форма `C:/Users/…`) |
| `docs/specs/lgs-settings.md` | 3 («пользователь Greensneak»), 62 (путь LGS) |

Отчёты (`docs/reports/`, 25 файлов):

| Файл | Строки |
|---|---|
| `0.1-release.md` | 7, 187 |
| `0.1-security-status.md` | (нет имени, см. п.6) |
| `72h-B-w6.md` | 8 |
| `72h-B-w7.md` | 16 |
| `72h-C-w9d.md` | 129 |
| `72h-D-w4.md` | 29, 34, 164 |
| `72h-D-w4b.md` | 8 |
| `72h-D-w4j.md` | 24 |
| `72h-E-w4.md` | 70 |
| `72h-H-w7.md` | 46 |
| `demo-review.md` | 44 |
| `e2e-migrate.log` | 18, 27, 43, 66, 3301; 8.3-форма: 4, 2170 |
| `hw-matrix-status.md` | 9 |
| `plan-72h-review.md` | 5 |
| `plan-72h-review-2.md` | 5 |
| `plan-review-local.md` | 4 |
| `release-verify-2.md` | 48 |
| `release-verify-3.md` | 67 |
| `release-verify-4.md` | 59 |
| `wave5-review.md` | 110 |
| `wave7-review.md` | 32 |
| `wave15-review.md` | 29 |
| `wave18-review.md` | 75 |
| `wave19-review.md` | 145, 154 |
| `wave23-review.md` | 19, 21, 102 |
| `wp0-build.md` | 8, 9 (включая `/c/Users/…`) |
| `leak-scan.md` | 12–37, 78, 79, 91, 102, 111 (метарезультат прошлого скана) |

## 2. Пути `C:\Users\…`

- Бэкслэши `C:\Users\`: 58 строк в 34 файлах (тот же набор, что в п.1,
  плюс `0.1-security-status.md:24`, `72h-final-demo.md:17,62`,
  `privacy-readonly-review.md:107`, `tools-audit.md:114`,
  `wave11-review.md:33`, `wave21-review.md:31,32`,
  `scripts/demo-dry-run.cmd:28`, `72h-H-w7.md:14`).
- Слэш-форма `C:/Users/`: 5 строк (`ghub-settings-schema.md:136`,
  `tools-audit.md:112`, `leak-scan.md:22,35,112`).
- MSYS-форма `/c/Users/…`: `wp0-build.md:9`.
- Локальные пути `D:\work\…` (репозиторий/worktrees, не персональные):
  `e2e-migrate.log:2`, `72h-D-w4b.md:4`, `72h-C-w1e.md:65`,
  `72h-C-w3c.md:76,77,83`, `demo-dry-run.log:2`,
  `0.1-g710-cli.md:3,4`, `0.1-e2e-real.md:41`.

## 3. Имена хостов

Единственное имя хоста этой машины — `MegaSuper`; 4 упоминания, все в
отчётах проверок (как результат проверки «не встречается»):

| Файл | Строка |
|---|---|
| `docs/reports/0.1-release.md` | 50 |
| `docs/reports/release-verify-2.md` | 47 |
| `docs/reports/release-verify-3.md` | 66 |
| `docs/reports/release-verify-4.md` | 58 |

В коде и конфигах хост-имя не встречается. Паттерны `DESKTOP-*`,
`LAPTOP-*`, адреса VPS/PVE/локальной сети в репозитории отсутствуют.

## 4. Токены/пароли — 0 находок

Проверено `git grep`/`rg` по: `ghp_*`, `github_pat_*`, `AKIA*`,
`BEGIN * PRIVATE KEY`, `Bearer <длинная строка>`, URLs вида
`user:***@`, значения по ключам `token/password/secret/api_key`,
`git remote -v` (кредов нет; `https://github.com/…`), `.envrc` (чистый,
только `devenv`). Псевдонаходки: minisign публичный ключ
(`packaging/linux/install.sh:12` — публичный, не секрет),
`user:***@mirror.example.org` (`openlogi-desktop/src/platform/updater.rs:364`
— тестовый плейсхолдер), `${{ secrets.* }}` в `.github/workflows/`
(ссылки на GitHub-секреты, не значения).

## 5. SHA-256 баз G HUB / LGS

Хэши реальной `settings.db` G HUB и её артефактов (персональный
отпечаток БД пользователя; сами по себе не секрет, но позволяют
сверить/опознать конкретную БД):

| Файл | Строки | Значение (маскировано) |
|---|---|---|
| `72h-D-w4.md` | 36 | `27329b32…4166ae` (settings.db) |
| `72h-D-w4.md` | 37 | `e657f748…25f7c` (WAL) |
| `72h-D-w4.md` | 42 | `299e9c45…3cdd01` (BLOB-запись) |
| `72h-D-w4.md` | 196 | `cda36a8c…47ffeff` (профиль `{09D92D75-…B899C0}.xml`) |
| `72h-D-w4.md` | 198 | `4bae3e68…719bd` (logi.cfg) |
| `72h-D-w4b.md` | 48–50 | `27329b32…4166ae`, `3a325819…0aebbd` |
| `e2e-migrate.log` | 19, 29 | `9f9741c9…67c5c6` (та же БД в другой сессии) |
| `e2e-migrate.log` | 31 | `1096dca8…2145c` (WAL) |
| `e2e-migrate.log` | 510–786 | `b885df8b…`, `cda36a8c…` (профили/блобы) |

Для LGS хэши баз в отчётах не зафиксированы (проверено по
`72h-D-w6.md`, `lgs-settings.md`).

## 6. Серийники и уникальные идентификаторы (docs/reports, docs/specs)

Реальное устройство (открытый пункт F17 `0.1-security-status.md:33,40`):

- `9F13…FE` — серийник реального приёмника `046d:c547` (G502 X):
  `hw-live-devices-priv.json:260`, `hw-g502-live-check.md:32`,
  `72h-C-w2.md:68`, `0.1-security-status.md:33,40`,
  `wave25-review.md:25,32`, `wave4-review.md:36,49,56,118`,
  `g502x-live-checklist.md:37,68,104,159,176,233,268`,
  `legacy-import-map.md:227`.
- В `hw-live-devices-priv.json` также USB-пути и Instance ID:
  `7&17733897&0&0000` (:82), `7&1BBC43E8&0&0000` (:94),
  `7&17733897&0&0002` (:214) — персонифицирующие пути Windows.
- В git-истории `9F13…FE` только в локальных ветках
  (`git branch -r --contains 034b5e72` — пусто, в `origin` не попал).

Фикстура/спека (не реальное устройство): `4F4C5201` — идентификатор
фикс-приёмника в `devinfo-contract.md:27,229,242`,
`devinfo-extension.md:389`, `g502x-live-checklist.md:22`,
`fixtures-replay.md:69`, `fixtures/devices/*/{profile,manifest}.json`
(`profile_route`); объявлен как спецификационный
(`wave24-review.md:69`).

## 7. Прочее (самонаходки, низкий приоритет)

- Имя «Ирина» как имя аудиоустройства-фикстуры:
  `crates/openlogi-cli/src/cmd/devices.rs:47,1423`,
  `docs/GEARPORT-CODE-MAP.md:340`, `72h-C-w1b.md:71` и др.
- Автор коммитов в истории — `anton@korovin.info` (426 коммитов);
  репозиторий публичный (`github.com/eightpaws/gearport`).
- Плейсхолдер `192.168.1.20` в `pair_address_placeholder` (локали) —
  типовой пример, не адрес пользователя.

## Итог

- П.1–3: ~70 строк в ~35 файлах — имя пользователя и пути локализованы
  в `docs/`, `tools/`, `scripts/` и 4 файлах кода (комментарий
  `sandbox.rs:617`, `cargo-msvc.cmd:4`, `ghub_probe.py:29`,
  `migrate_plan.py:688`).
- П.4: секретов нет.
- П.5–6: остаются хэши `settings.db` и USB-пути в
  `hw-live-devices-priv.json` (со статусом F17, на усмотрение
  мейнтейнера).

## Чем проверено

- `rg -i greensneak` — 62 строки / 31 файл.
- `rg -F 'C:\Users'` — 58 строк; `rg -F 'C:/Users'` — 5; `rg -i GREENS~1`
  — 8; `rg -i megasuper` — 4.
- `rg -iE '[0-9a-f]{64}'` — 165 строк в `docs/`, 373 в логах
  (выборка по контексту БД/профилей для п.5).
- `git grep` по паттернам `ghp_`, `github_pat_`, `AKIA`, `PRIVATE KEY`,
  `Bearer`, `://user:***@` — 0 находок.
- `git branch -r --contains 034b5e72` — `9F13…FE` только локально.
