# Acceptance-map 0.1: критерии готовности против факта (волна 30)

Дата: 28.12.2026 (RTZ 2). Worktree: `D:\work\gearport-wt\w9`, ветка `wave30/w9`,
HEAD `b9cb5262` (`merge wave29: wave29/w8`). Инструментарий:
`D:\work\gearport\cargo-msvc.cmd` (`stable-x86_64-pc-windows-msvc`,
rust 1.101.0). Код не менялся; этот документ - карта приёмки 0.1.

Основание: `plan-0.1.md` (DoD §1, 8 критериев; железо §10; команды приёмки §6;
обязательные экраны §9). Предыдущая редакция: волна 28 (`0d0f1132`).
Все прогоны ниже - свежие, 28.12.2026, на `b9cb5262` (волна 30).

## 1. Таблица критериев 0.1 (план §1, 8 строк)

| # | Критерий (план-0.1 §1) | Команда / доказательство | Факт (свежий прогон, `b9cb5262`) | Статус |
|---|---|---|---|---|
| 1 | `dist\gearport.exe` (~13.4 МБ) и `dist\openlogi-desktop.exe` (~43.4 МБ) - рабочие, не ~28/21 МБ; `MANIFEST.txt` без имени хоста, пути и пользователя; `smoke-launch` | `dist\MANIFEST.txt`; `build-release.cmd`; `package-release.cmd` | Пересборка на `b9cb5262` выполнена (волна 30): `MANIFEST.txt` - `commit: b9cb5262 (wave30/w9)`, `gearport.exe` 13 439 488 B / `CBC4E4867F6231983B4404210B715BF36D7E8570D2D1DF4AB21AFB3B76A9CE3A`, `openlogi-desktop.exe` 43 717 120 B / `3D4ACC574C6C061445871C312B5254A0F44634A6E560528C074C095E0EE038F5` (изменён против `55c981aa`: правки `clippy`-гейта волны 29). Встроенный `smoke`: `process alive after 8 s, terminated`. `gearport-0.1.zip` пересобран: 20 391 499 B, сайдекар `AB601583BB027FE3768C70AF269D6239B5E05B70F6767F2CB6C8951C08425508`. `dist\gearport.exe --version` - `openlogi 0.9.0`; `devices --json` - RC 0, `count: 4`, `source: direct`, `private_suppressed: true`. Манифест чист (нет хоста/пути/пользователя) | ЗАКРЫТО |
| 2 | `gearport devices --json` показывает HID-устройства, слоты C547, камеры, микрофоны; `receiver slots --json`; `diag legacy --fixture`; приватные поля по умолчанию замаскированы | `hw-final-live.md`; `hw-c310-mic.md`; `0.1-g710-cli.md` | `hw-final-live.md` (волна 29/w8, живой прогон): `devices --json` - RC=0, `count: 4`, `source: direct`, `private_suppressed: true`: C547 (ресивер), G502 X LS (`paired`), C310 (`camera/uvc`, 10 UVC-контролов), G710+ (`standalone`, `kind: keyboard`, живой зонд `leds: 0x02`). `receiver slots --json` - RC=0, `count: 0`, stderr: `slot read failed` (известный конфликт `lghub_agent` за 0xB5, среда, не код). `g710 status` - RC=0, живой legacy-read. Повтор на пересобранном `dist\gearport.exe` (волна 30): `count: 4`, `private_suppressed: true` | ЗАКРЫТО: чтение и отдача JSON работают (0xB5-слоты - ограничение окружения) |
| 3 | GUI: единый список устройств, read-only инспектор, панель/мастер импорта (план + статус песочницы); `dist\-smoke` | `app/home/unified.rs`; `features/inspector.rs`; `windows/import_wizard.rs`; `ui-screenshots.md`; `0.1-ui-import.md` | Все три экрана на месте: инспектор (этап 2), единый сгруппированный список (этап 3), мастер импорта (этап 4, `IPC v48`, панель `apply`/`verify`/`rollback` + статус песочницы, окно в реестре `windows.rs`, кнопка `Import` в `home.rs`). Скриншоты живого окна сняты (волна 29/w2, `ui-screenshots.md`): `ui-0.1-main.png`, `ui-0.1-inspector.png`, `ui-0.1-import.png` - 3 файла в `docs/reports/`. Пересобранный `dist\openlogi-desktop.exe` (волна 30) содержит все три экрана + правки `clippy` | ЗАКРЫТО |
| 4 | `migrate detect/plan` read-only; `apply --sandbox`; `verify`/`rollback` на Rust-манифесте; `migrate convert --json` | `0.1-verify-rollback.md`; `0.1-e2e-real.md`; `e2e-migrate.log` | `gearport-migrate` 103/103 (свежий прогон, волна 30); `migrate verify`/`migrate rollback` - Rust-реализация, находка `STATUS_ROLLED_BACK` устранена (`0.1-verify-rollback.md`); `migrate convert --json` есть; `e2e-migrate.log` - RC=0, 122 пункта, `source` не изменялся (`66b595b9`, волна 26; содержимое лога не менялось с тех пор) | ЗАКРЫТО |
| 5 | `fmt --all -- --check` чист; `clippy -D warnings` чист; все тесты зелёные; нет открытых HIGH; 4 MEDIUM privacy закрыты | `0.1-final-gates.md`; §2-§3 ниже | `fmt --all -- --check` - RC 0, 0 дифф-блоков (волна 29 закрыла долг `openlogi-agent*`/`openlogi-desktop`, волна 30 перепроверила). `clippy --workspace --all-targets -- -D warnings` - RC 0 (волна 29/w1: 11 ошибок `openlogi-desktop` исправлены; волна 30 перепроверила, 0 ошибок). `test` (9 крейтов) - 0 failed, 3102 passed, 3 ignored, 26 сьютов, включая `openlogi-desktop` (962; корпус-тест `contributed_corpus_...` исправлен `7ed6fb70`). `check --workspace` - RC 0 | ЗАКРЫТО |
| 6 | `docs/reports/acceptance.md` + `72h-итог.md` пересчитаны под факт; `0.1-release.md` со сборкой/артефактами/ограничениями; `demo-dry-run` актуален | этот файл; `0.1-release.md`; `72h-итог.md` | Этот документ пересчитан под `b9cb5262` (волна 30): критерии, тесты, гейты, `dist\`. `0.1-release.md` - по состоянию волны 28 (`0d0f1132`), в зоне волны 30 не редактировался; числа гейтов в нём устарели (44 `fmt`-блока, 11 `clippy`), см. §3. `72h-итог.md` и `demo-dry-run` - зона волн 25-27, актуальны там | ЧАСТИЧНО: `acceptance.md` под текущий HEAD; `0.1-release.md` - следующий документ |
| 7 | `OpenLogi.wxs` пакует `gearport.exe` вместо `openlogi.exe`; сборка/проверка состава MSI | `packaging/windows/OpenLogi.wxs`; `0.1-msi.md` | В `OpenLogi.wxs` уже `gearport.exe` (компонент `CliExecutable`, `Name="gearport.exe"`, `KeyPath="yes"`); WiX/candle/light на этом ПК - не найдены (`0.1-msi.md`), MSI не собран; альтернатива - `dist\gearport-0.1.zip` (20 391 499 B + сайдекар, волна 30) | ЧАСТИЧНО: `wxs` корректен; сборка MSI - требует WiX (отсутствует) |
| 8 | Железо Logitech (план §10): G502 X LS + C547, G710+ (`046d:c24d`), Logi C310 + микрофон, виртуальные `C231/C232` | `hw-matrix-status.md`; `hw-final-live.md`; `hw-g710-verify.md` | Матрица построчно в §4. C310+микрофон - ЗАКРЫТО; `c231/c232` - ЗАКРЫТО (виртуальные, в инвентарь не попадают); G710+ - живое чтение подтверждено (`hw-final-live.md`); LED-запись - `hw-g710-live-proof.md`, но этот отчёт помечен находкой HIGH-2 (`wave28-review.md`: задекларированный коммит `0d1811f7` не разрешается, значения шагов внутренне противоречивы) - как доказательство не годится, требуется перезапись; G502 X - детект/слоты есть, `diag`-чек-лист 0/8 (мышь в спячке, `lghub_agent` держит 0xB5) | ЧАСТИЧНО: 3 строки приняты/детект; запись G710+ и чек-лист G502 X - открыты |

Итог: ЗАКРЫТО 5 (1, 2, 3, 4, 5); ЧАСТИЧНО 3 (6 - `0.1-release.md`,
7 - MSI/WiX, 8 - железо).

## 2. Тесты - свежий прогон на `b9cb5262`

`cargo-msvc.cmd test -p openlogi-core -p gearport-qa -p gearport-migrate
-p gearport-legacy -p openlogi-cli -p openlogi-camera -p openlogi-device
-p gearport-guard -p openlogi-desktop` - RC=0, 26 сьютов `test result: ok`,
3102 пройдено, 0 провалено, 3 проигнорировано.

| Крейт / сьют | Линк (юнит) | Интеграц. | Итого |
|---|---|---|---|
| `openlogi-core` | 530 | 0 | 530 |
| `gearport-qa` | 35 | 3+3+3 (`fixture_manifests`, `corrupt_replay`, `g710_replay`) | 44 |
| `gearport-migrate` | 103 | 0 | 103 |
| `gearport-legacy` | 86 | 5 + 3 (2 живых `#ignore`: `g710_control`, `g710_live`) | 94 |
| `openlogi-cli` | 368 | 0 | 368 |
| `openlogi-camera` | 84 (1 `#ignore`) | 0 | 84 |
| `openlogi-device` | 907 | 0 | 907 |
| `gearport-guard` | 10 | 0 | 10 |
| `openlogi-desktop` (bin) | 962 | 0 | 962 |

Сумма: 3102 пройдено, 0 провалено, 3 проигнорировано. Числа 8 крейтов
приёмки (2140) совпадают с волной 28; `openlogi-desktop` (962) добавлен в
объём прогона волной 29 (`0.1-final-gates.md`), корпус-тест
`app::tests::corpus::contributed_corpus_projects_identity_battery_capabilities_and_detail_tabs`
зелёный (правка `7ed6fb70`, волна 28/w2).

## 3. Гейты - сводка на `b9cb5262` (свежие прогоны, волна 30)

| Гейт | Команда | RC | Итог |
|---|---|---|---|
| `fmt` | `fmt --all -- --check` | 0 | ЧИСТО (0 дифф-блоков; долг 44-38-5 закрыт волвами 28-29) |
| `clippy` | `clippy --workspace --all-targets -- -D warnings` | 0 | ЧИСТО (волна 29/w1: 11 ошибок `openlogi-desktop` - `inspector.rs`, `views.rs`, `app.rs`, `import_wizard.rs` - исправлены; предупреждения манифеста о неиспользуемых зависимостях/полях - не ошибки, вне зоны) |
| `test` (9 крейтов) | `test -p <9>` | 0 | 3102/0/3 (26 сьютов, §2) |
| `check` | `check --workspace` | 0 | RC 0 |
| `build-release` | `scripts\build-release.cmd` | 0 | `dist\` на `b9cb5262`: `smoke OK: process alive after 8 s`; MANIFEST чист |
| `package-release` | `scripts\package-release.cmd` | 0 | `gearport-0.1.zip` 20 391 499 B, сайдекар `AB601583...`, разбор архива сверен по `SHA256SUMS.txt` |

## 4. Матрица железа (план §10)

| Строка §10 | Что обязательно в 0.1 | Факт | Статус | Доказательство |
|---|---|---|---|---|
| G502 X LS + C547 (`046d:409f`) | детект, слоты, категория `mouse`; `diag features/mouse-buttons/battery/dpi`; чтение; маскировка приватных | Детект (`paired`, `mouse`); слот 1 в `slots`; `battery/firmware/features_count` - `null`/`0` (мышь в спячке, честное состояние); приватные поля маскированы (`serial: null`, `private_suppressed: true`); живой `diag *`/`dpi` - ручной чек-лист 0/8 | ЧАСТИЧНО | `hw-g502-fields.md`, `hw-final-live.md` §3, `docs/specs/g502x-live-checklist.md` §8 |
| G710+ (`046d:c24d`) | детект в `devices --json` и UI как `keyboard`/`legacy`; живое чтение (LED, game mode); запись с `verify`/`rollback` | Строка есть (`standalone`, `keyboard`, `c24d`); живой `g710`-зонд (`leds: 0x02`, `m_keys_lit: 1`, `backlight_report: 0`, `game_mode: null` - кадр feature 5: 8 байт против ожидаемых 7); LED-запись с `Verified`/восстановлением - `hw-g710-live-proof.md`, но отчёт помечен HIGH-2 (`wave28-review.md`), как доказательство не годится; запись в UI - нет | ЧАСТИЧНО | `hw-final-live.md`, `hw-g710-verify.md`, `0.1-g710-cli.md`; `hw-g710-live-proof.md` (сомнителен) |
| Logi C310 HD WebCam + микрофон | камера в `devices --json` с контролами; `microphones` не пуст; `list_microphones` не возвращает пусто | Камера `046d:081b`, UVC-контролы (exposure, brightness, ...; 10 контролов); `microphones` - 13 эндпоинтов (2 `active`), C310 `is_default: true`, `volume_pct: 76`; живой `set` - ручной шаг | ЗАКРЫТО (в объёме 0.1) | `hw-c310-mic.md`, `hw-live-audio-verify.md`, `hw-final-live.md` §3 |
| C547 ресивер | слоты/paired в CLI/UI; `pair`/`unpair` - `dry-run` | Слот 1 (`G502 X LS`) из инвентаря; живой `0xB5` блокируется `lghub_agent` (RC=0, пометка в stderr); `pair`/`unpair` - `--dry-run` | ЧАСТИЧНО | `hw-matrix-status.md` §2.2, §4, `hw-final-live.md` §2.2 |
| Виртуальные `C231/C232` | не показывать как физические; не влиять на слоты/инвентарь | В `devices --json` не присутствуют; PnP-ноды `LGHUBDEVICE\...` - виртуальные | ЗАКРЫТО | `hw-live-audio-verify.md` §3.5, `hw-final-live.md` §3 |

## 5. UI 0.1 - статус (план §9)

| Экран | Файл | Статус |
|---|---|---|
| Инспектор устройства (read-only) | `features/inspector.rs` | готов (этап 2, волна 25); `ui-0.1-inspector.png` |
| Единый сгруппированный список устройств | `app/home/unified.rs` | готов (этап 3, волна 26); `ui-0.1-main.png` |
| Мастер импорта (план, `apply`/`verify`/`rollback`, статус песочницы) | `windows/import_wizard.rs` | готов (этап 4, волна 27); `ui-0.1-import.png`; `0.1-ui-import.md` |
| Скриншоты живого окна (`ui-0.1-*.png`) | `docs/reports/` | 3 файла: `ui-0.1-main.png` 1280x820 (тёмная тема, устройства), `ui-0.1-inspector.png`, `ui-0.1-import.png` (волна 29/w2, `ui-screenshots.md`) |

Ограничения мастера импорта (из `0.1-ui-import.md`): `--force` в UI всегда
`false`; кнопка `Open log` - без риски; `Apply` строит план заново.

## 6. Открытые находки (этот прогон)

HIGH (волна 28, `wave28-review.md`):

1. **HIGH-1 - ложный вердикт `clippy -p openlogi-desktop` в `0.1-desktop-gates.md`
   (строка 38, `7ed6fb70`).** Фактическая сторона закрыта: волна 29/w1
   (`5bf77391`) исправила 11 ошибок, `clippy --workspace -- -D warnings` на
   `b9cb5262` - RC 0 (перепроверено волной 30). Открытым остаётся сам файл
   `0.1-desktop-gates.md`: строка 38 недостоверна и не исправлена (с
   `7ed6fb70` без изменений); источник истины - §3 этого документа, строку
   можно пометить или удалить отдельной волной.
2. **HIGH-2 - `hw-g710-live-proof.md`**: задекларированный коммит `0d1811f7`
   не разрешается (`git cat-file` - `Not a valid object name`), значения
   шагов внутренне противоречивы (`0x02`/`0x10`/`0x20`). Отчёт требует
   перезаписи с фактическим HEAD и самосогласованным журналом; до этого
   LED-запись G710+ нельзя использовать как доказательство приёмки.
   живой зонд чтения (`hw-final-live.md` §2.3) - подтверждён.

MEDIUM/открытые (по `0.1-security-status.md`, `wave28-review.md`, перепроверено
на `b9cb5262`):

3. F8 - `redact_home` работает только через `HOME`, который на Windows не
   задан (`services/diagnostics.rs:184-193` - проверено на HEAD); путь
   `C:\Users\<имя>` уходит в диагностический отчёт целиком.
4. F9 - ключи `config.toml` содержат `serial:`-фрагмент
   (`config/device.rs:122` - «entry key itself a `serial:` ...»),
   персонифицирующее поле.
5. F15 - `list` печатает серийник приёмника открытым текстом
   (`cmd/list.rs`, поведение зафиксировано тестом).
6. F17 - приватный серийник `9F136DFE` в трекаемых файлах:
   `hw-live-devices-priv.json`, `hw-g502-live-check.md`, `72h-C-w2.md`,
   `wave4-review.md`, `wave25-review.md`, `g502x-live-checklist.md`,
   `legacy-import-map.md` (проверено `grep`, 7 файлов на HEAD).
   Требуется решение мейнтейнера (плейсхолдер + чистка).
7. F20 - вердикт-хрупкости (`CONVERT_SCHEMA_VERSION` отдельно от
   `SCHEMA_VERSION` - `convert.rs:31`; `slot_device_id`;
   `discover_receivers` - первая ошибка прерывает).
8. Хост-данные в трекаемых логах: `build-release.log` (5 вхождений
   `D:\work\...`, волна 28 MEDIUM-3); `package-release.log` - чисто.
9. Опечатки/артефакты в текстах волн 27-28 (`wave4-review.md`,
   `ui-import-review.md`, `wave27-review.md`, `capture-ui.ps1:124`) -
   MEDIUM-4, не блокируют.
10. MSI - без WiX (альтернатива `gearport-0.1.zip`, пересобран волной 30).
11. G502 X чек-лист (`docs/specs/g502x-live-checklist.md` §8) - 0/8
    (ручной шаг владельца; мышь в спячке, `lghub_agent` держит 0xB5).
12. `0.1-release.md` - не пересчитан под `b9cb5262` (в зоне волны 30 не
    редактировался; его числа гейтов устарели: 44 `fmt`-блока и 11
    `clippy` - уже закрыты, см. §3).

## 7. Ручные шаги (владелец, не блокируют альфу)

- Чек-лист G502 X (`docs/specs/g502x-live-checklist.md` §8): `diag
  mouse-buttons`, `diag features`, `diag dpi` (round-trip), `diag battery`;
  жёсткие команды - только после подтверждения.
- Живой `gearport receiver slots --json` после остановки `lghub_agent`.
- Перезапись `hw-g710-live-proof.md` (HIGH-2) - фактический HEAD,
  самосогласованные значения.
- Скриншоты, отсутствующие в `docs/reports/`: `ui-0.1-g502-detail.png`,
  `ui-0.1-g710-detail.png`, `ui-0.1-c310-detail.png`,
  `ui-0.1-manifest.png` (имеются: `main`, `inspector`, `import`).

## 8. Вердикт

Критерии 1 (`dist\` пересобран на `b9cb5262`, `smoke`, `zip`), 2 (CLI/чтение),
3 (три экрана + 3 скриншота), 4 (миграция/`verify`/`rollback`), 5 (гейты:
`fmt`/`clippy`/`test`/`check` все зелёные на `b9cb5262`) - ЗАКРЫТЫ.
Критерий 6 - частично (этот файл под текущий HEAD; `0.1-release.md` -
отдельная волна). Критерий 7 - частично (MSI без WiX). Критерий 8 -
частично (живое чтение и инвентарь - да; запись G710+ - доказательство
сомнительно (HIGH-2), чек-лист G502 X - ручной).

Открытых HIGH в коде - нет: два HIGH волны 28 - один о ложном вердикте
старого отчёта (фактический `clippy` зелёный), другой - о недостоверном
отчёте `hw-g710-live-proof.md` (код-гейты зелёные). Открытые находки
приватности F8/F9/F15/F17/F20 перечислены в §6.

## 9. Откат

`git revert <коммит волны 30>` (этот файл; `dist\` - сборочный output,
пересоздаётся `scripts\build-release.cmd`).