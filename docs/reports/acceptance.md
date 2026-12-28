# Acceptance-map 0.1: критерии готовности против факта

Дата: 28.12.2026 (RTZ 2). Worktree: `D:\work\gearport-wt\w9`, ветка `wave28/w9`,
HEAD `0d0f1132` (`merge wave27: wave27/w9`). Инструментарий:
`D:\work\gearport\cargo-msvc.cmd` (`stable-x86_64-pc-windows-msvc`,
rust 1.101.0). Код не менялся; этот документ - карта приёмки 0.1.

Основание: `plan-0.1.md` (DoD §1, 8 критериев; железо §10; команды приёмки §6;
обязательные экраны §9). Предыдущая редакция: волна 23 (`2c41568d`), волна 27
(`121565fa`). Все прогоны ниже - свежие, 28.12.2026, на `0d0f1132`.

## 1. Таблица критериев 0.1 (план §1, 8 строк)

| # | Критерий (план-0.1 §1) | Команда / доказательство | Факт (свежий прогон, `0d0f1132`) | Статус |
|---|---|---|---|---|
| 1 | `dist\gearport.exe` (~13.4 МБ) и `dist\openlogi-desktop.exe` (~43.4 МБ) - рабочие, не ~28/21 МБ; `MANIFEST.txt` без имени хоста, пути и пользователя; `smoke-launch` | `dist\MANIFEST.txt`; `release-verify-3.md`; `smoke-launch.py` | `dist\MANIFEST.txt`: `commit: 121565fa (wave27/w9)`, `gearport.exe` 13 439 488 B / `B1E201E4...`, `openlogi-desktop.exe` 43 406 336 B / `90EBFD75...`. Артефакты застейжены на `121565fa` и НЕ пересобраны на текущем дереве (между `121565fa` и `0d0f1132` добавлены `g710.rs` +394, `import_wizard.rs` +1104, `IPC 48`); `smoke-launch` на застейженном `dist\openlogi-desktop.exe` - `PASS: process alive after 8 s` (`release-verify-3.md`) | ЧАСТИЧНО: артефакты валидны на `121565fa`; пересборка `dist\` на `0d0f1132` - не сделана |
| 2 | `gearport devices --json` показывает HID-устройства, слоты C547, камеры, микрофоны; `receiver slots --json`; `diag legacy --fixture`; приватные поля по умолчанию замаскированы | `gearport devices --json`; `g710 status`; `hw-matrix-status.md`; `hw-g710-verify.md`; `0.1-g710-cli.md` | `devices --json` - RC=0, `count: 4`, `source: direct`, `private_suppressed: true`: C547 (ресивер), G502 X LS (`paired`), C310 (`camera/uvc`), G710+ (`standalone`, `kind: keyboard`, `transport: raw`, живой зонд `leds: 0x02`, `m_keys_lit: 1`, `game_mode: null`); `receiver slots --json` - RC=0, `count: 0`, stderr: `slot read failed: no pairing slot could be read` (известный конфликт `lghub_agent` за 0xB5, `hw-matrix-status.md` §4); `g710 status` - RC=0, живой legacy-read | ЗАКРЫТО: чтение и отдача JSON работают (0xB5-слоты - ограничение окружения, не код) |
| 3 | GUI: единый список устройств, read-only инспектор, панель/мастер импорта (план + статус песочницы); `dist\-smoke` | `app/home/unified.rs`; `features/inspector.rs`; `windows/import_wizard.rs`; `0.1-ui-*.md`; `0.1-g710-cli.md` | Все три экрана на месте: инспектор (этап 2, `features/inspector.rs`), единый сгруппированный список (этап 3, `app/home/unified.rs`), мастер импорта (этап 4, `windows/import_wizard.rs`, 1104 строки, `IPC v48`, кнопки `apply`/`verify`/`rollback` + статус песочницы, `windows.rs`-реестр, кнопка `Import` в `home.rs`). Скриншоты живого окна - не сделаны. `dist\` не пересобран под `0d0f1132` (см. №1) | ЧАСТИЧНО: код всех экранов есть; скриншоты/`dist`-сборка - не сделаны |
| 4 | `migrate detect/plan` read-only; `apply --sandbox`; `verify`/`rollback` на Rust-манифесте; `migrate convert --json` | `0.1-verify-rollback.md`; `0.1-e2e-real.md`; `e2e-migrate.log` | `gearport-migrate` 103/103 (свежий прогон); `migrate verify`/`migrate rollback` - Rust-реализация, устранена находка `STATUS_ROLLED_BACK` (`0.1-verify-rollback.md`); `migrate convert --json` - есть; `e2e-migrate.log` - RC=0, 122 пункта, `source` не изменялся | ЗАКРЫТО |
| 5 | `fmt --all -- --check` чист; `clippy -D warnings` чист; все тесты зелёные; нет открытых HIGH; 4 MEDIUM privacy закрыты | `fmt`/`clippy`/`test` - §3 | `fmt --check` - КРАСНЫЙ (RC 1, 44 блока, `0.1-gates.md` на `121565fa` зафиксировал 27; на `0d0f1132` добавился `windows/import_wizard.rs` - 14); `clippy` 8 крейтов - RC 0, чисто; `clippy -p openlogi-desktop` - RC 101, 11 ошибок (расширено с 5: новый `import_wizard.rs`); `test` 8 крейтов - 0 failed (2140 passed, 3 ignored); `check --workspace` - RC 0; открытых HIGH - нет; 4 MEDIUM privacy закрыты (`0.1-privacy-fixes.md`) | ЧАСТИЧНО: тесты и 8-крейневый `clippy` зелёные; `fmt` красный (44), `openlogi-desktop` `clippy` - 11 |
| 6 | `docs/reports/acceptance.md` + `72h-итог.md` пересчитаны под факт; `0.1-release.md` со сборкой/артефактами/ограничениями; `demo-dry-run` актуален | этот файл; `0.1-release.md`; `72h-итог.md`; `demo-dry-run.md` | Этот документ и `0.1-release.md` обновлены под `0d0f1132`; `72h-итог.md` и `demo-dry-run` - в зоне волн 25-27 и актуальны там | ЗАКРЫТО (объём волны 28: этот файл + `0.1-release.md`) |
| 7 | `OpenLogi.wxs` пакует `gearport.exe` вместо `openlogi.exe`; сборка/проверка состава MSI | `packaging/windows/OpenLogi.wxs`; `0.1-msi.md` | В `OpenLogi.wxs` уже `gearport.exe` (строка 167, `Name="gearport.exe"`, `KeyPath="yes"`); WiX/candle/light на этом ПК - не найдены, MSI не собран, зафиксировано в `0.1-msi.md`; альтернатива - `dist\gearport-0.1.zip` (20 298 240 B, `29DE1BDF...` + `.sha256`-сайдкар) | ЧАСТИЧНО: `wxs` корректен; сборка MSI - требует WiX (отсутствует) |
| 8 | Железо Logitech (план §10): G502 X LS + C547, G710+ (`046d:c24d`), Logi C310 + микрофон, виртуальные `C231/C232` | `hw-matrix-status.md`; `hw-g710-verify.md`; `hw-g502-*`; `hw-c310-mic.md` | Матрица построчно в §4 ниже: C310+микрофон - ЗАКРЫТО; `c231/c232` - ЗАКРЫТО (не выдаются за физические); G710+ - живой `g710`-зонд, фикс `remap` (волна 27), запись `9` - USBPcap-эталон; G502 X - детект/слоты, чек-лист 0/8 (мышь в спячке, `lghub_agent` держит 0xB5) | ЧАСТИЧНО: 2 строки приняты, 3 - частично (ручной чек-лист) |

Итог: ЗАКРЫТО 3 (2, 4, 6); ЧАСТИЧНО 5 (1, 3, 5, 7, 8); открытых HIGH - нет;
все шаги, блокирующие «живую 0.1», перечислены в §6.

## 2. Тесты - свежий прогон на `0d0f1132`

`cargo-msvc.cmd test -p openlogi-core -p gearport-qa -p gearport-migrate
-p gearport-legacy -p openlogi-cli -p openlogi-camera -p openlogi-device
-p gearport-guard` - 0 failed:

| Крейт | Линк (юнит) | Интеграц. | Итого |
|---|---|---|---|
| `openlogi-core` | 530 | 0/0 | 530 |
| `gearport-qa` | 35 | 9 (3+3+3) | 44 |
| `gearport-migrate` | 103 | 0 | 103 |
| `gearport-legacy` | 86 | 8 (+2 `#ignore` живые G710) | 94 |
| `openlogi-cli` | 368 | 0 | 368 |
| `openlogi-camera` | 84 (1 `#ignore`) | 0 | 84 |
| `openlogi-device` | 907 | 0 | 907 |
| `gearport-guard` | 10 | 0 | 10 |

Сумма: 2140 пройдено, 0 провалено, 3 проигнорировано.

Поправка к заданиям приёмки: «`core 529`» - число волн 21/22 (`2c41568d`);
свежий прогон на `0d0f1132` даёт 530. Остальные числа задания совпадают:
`qa 35`, `migrate 103`, `legacy 86`, `cli 368`, `camera 84`, `device 907`,
`guard 10`. Волна 27 (`121565fa`) давала `cli 359`, `legacy 86` (+3
`remap_table_from_usages`), `qa 35+3+3+3` - изменения только тестовые.

## 3. Гейты - сводка на `0d0f1132` (свежие прогоны)

| Гейт | Команда | RC | Итог |
|---|---|---|---|
| `fmt` | `fmt --all -- --check` | 1 | КРАСНЫЙ: 44 блока «Diff in» (`0.1-gates.md` на `121565fa`: 27; прирост - `windows/import_wizard.rs` 14, `openlogi-agent*` 4) |
| `clippy` (8 крейтов приёмки) | `clippy -p openlogi-cli -p gearport-migrate -p gearport-legacy -p gearport-qa -p openlogi-camera -p openlogi-device -p gearport-guard -p openlogi-core --all-targets -- -D warnings` | 0 | ЧИСТО |
| `clippy` (доп.) | `clippy -p openlogi-desktop --all-targets -- -D warnings` | 101 | 11 ошибок (`inspector.rs:122` `unnested_or_patterns`; `views.rs:484` `too_many_lines` 106/100, `:488`,`:606`,`import_wizard.rs:221` `needless_pass_by_value`; `import_wizard.rs:249`, `app.rs:404` `match_same_arms`; `import_wizard.rs:446-447` `redundant_closure`; `import_wizard.rs:824` `needless_pass_by_ref`; `import_wizard.rs:968` `unwrap_or_default`); на `121565fa` было 5 |
| `test` (8 крейтов) | `test -p <8>` | 0 | 2140/0 (3 `#ignore`) |
| `check` | `check --workspace` | 0 | RC 0 (манифест-предупреждения не фатальны) |

## 4. Матрица железа (план §10)

| Строка §10 | Что обязательно в 0.1 | Факт (свежие прогоны, `0d0f1132`) | Статус | Доказательство |
|---|---|---|---|---|
| G502 X LS + C547 (`046d:409f`) | детект, слоты, категория `mouse`; `diag features/mouse-buttons/battery/dpi`; чтение; маскировка приватных | Детект (`paired`, `mouse`); слот 1 в `slots`; `battery/firmware/features_count` - `null`/`0` (мышь в спячке, честное состояние); приватные поля маскированы (`serial: null`, `private_suppressed: true`); живой `diag *`/`dpi` - ручной чек-лист 0/8 | ЧАСТИЧНО | `hw-g502-fields.md`, `hw-g502-live-check.md`, `hw-matrix-status.md` §2 |
| G710+ (`046d:c24d`) | детект в `devices --json` и UI как `keyboard`/`legacy`; живое чтение (LED, game mode); запись с `verify`/`rollback` | Строка есть (`standalone`, `keyboard`, `c24d`); живой `g710`-зонд (`leds: 0x02`, `m_keys_lit: 1`, `backlight_report: 0`, `game_mode: null` - 8-байтный кадр); `g710 status/leds/backlight/game-mode/profile/remap` - живые сессии (`hw-g710-verify.md`); фикс `remap` (`821c2dab`); запись фичи 9 не верифицируема по `read-back` - USBPcap-эталон; запись в UI - нет | ЧАСТИЧНО | `hw-g710-verify.md`, `0.1-g710-cli.md` |
| Logi C310 HD WebCam + микрофон | камера в `devices --json` с контролами (чтение/базовый `set`); `microphones` не пуст; `list_microphones` не возвращает пусто | Камера `046d:081b`, UVC-контролы (exposure, brightness, ...); `microphones` - 13 эндпоинтов, C310 `active`, `is_default: true`, `volume_pct: 76`; живой `set` - ручной шаг | ЗАКРЫТО (в объёме 0.1) | `hw-c310-mic.md`, `hw-live-audio-verify.md` |
| C547 ресивер | слоты/paired в CLI/UI; `pair`/`unpair` - `dry-run`; `c231/c232` - виртуальные | Слот 1 (`G502 X LS`) из инвентаря; живой `0xB5` блокируется `lghub_agent` (RC=0, пометка в stderr); `pair`/`unpair` - `--dry-run` | ЧАСТИЧНО | `hw-matrix-status.md` §2.2, §4 |
| Виртуальные `C231/C232` | не показывать как физические; не влиять на слоты/инвентарь | В `devices --json` не присутствуют; PnP-ноды `LGHUBDEVICE\...\C231/C232` - виртуальные | ЗАКРЫТО | `hw-live-audio-verify.md` §3.5 |

Итог §10: приняты C310+микрофон и `c231/c232`; частично - G502 X LS
(детект/слоты, чек-лист 0/8), C547 (инвентарные слоты, живой `0xB5` -
G HUB), G710+ (чтение + `remap`-фикс, запись фичи 9 - USBPcap).

## 5. UI 0.1 - статус (план §9)

| Экран | Файл | Статус |
|---|---|---|
| Инспектор устройства (read-only) | `features/inspector.rs` | готов (этап 2, волна 25/w6) |
| Единый сгруппированный список устройств | `app/home/unified.rs` | готов (этап 3, волна 26/w6) |
| Мастер импорта (план, `apply`/`verify`/`rollback`, статус песочницы) | `windows/import_wizard.rs` | готов (этап 4, волна 27/w6, `IPC v48`; окно в `windows.rs`-реестре, кнопка `Import` в `home.rs`); приёмка: `0.1-ui-import.md` |
| Скриншоты живого окна (`ui-0.1-*.png`) | - | не сделаны (0 файлов `docs/reports/*.png`) - ручной шаг владельца |

Ограничения мастера импорта (из `0.1-ui-import.md`): `--force` в UI всегда
`false`; кнопка `Open log` - без риски; `Apply` строит план заново.

## 6. Открытые пункты (этот прогон)

1. `fmt --check` красный: 44 блока («в работе» по заданию): `openlogi-desktop`
   (33: `import_wizard.rs` 14, `inspector.rs` 9, `app/home/views.rs` 2,
   `app/tests.rs` 2, `app/home/unified.rs` 2, `state.rs` 2, `runtime.rs` 1,
   `services/ipc.rs` 1), `openlogi-cli/src/cmd/g710.rs` 6,
   `openlogi-agent-core/src/migrate.rs` 3, `openlogi-agent/src/server.rs` 1,
   `openlogi-agent/src/bin/mock_agent.rs` 1. Закрывается `fmt --all`
   (отдельная волна, код не меняется в этой).
2. `clippy -p openlogi-desktop` - 11 ошибок (см. §3) - в зоне UI 0.1.
3. Корпус-тест `openlogi-desktop`: `app::tests::corpus::contributed_corpus_projects_identity_battery_capabilities_and_detail_tabs`
   - `FAILED` (`corpus.rs:71`, `assert!(state.devices().iter().all(|record|
   !record.is_online()))`), 961/1 на свежем прогоне; воспроизводится на
   чистом HEAD, волной не является (зафиксирован в `72h-B-w8c`,
   `0.1-ui-import.md`, `0.1-gates.md`).
4. `dist\` не пересобран на `0d0f1132` (застейжены артефакты `121565fa`;
   нет `g710`-подкоманд, нет `import_wizard`, `IPC 47`).
5. Скриншоты живого окна (`ui-0.1-*.png`) - не сделаны.
6. Живые `0xB5`-слоты C547 - блокируются `lghub_agent` (окружение);
   запись в G710 - USBPcap-эталон (план 0.2).
7. MSI - без WiX (альтернатива `gearport-0.1.zip`).
8. G502 X чек-лист - 0/8 (мышь в спячке; ручной шаг владельца).

## 7. Ручные шаги (владелец, не блокируют альфу)

- Чек-лист G502 X (`docs/specs/g502x-live-checklist.md` §8): `diag
  mouse-buttons` (ожидать `slots: 11`), `diag features`, `diag dpi`
  (round-trip), `diag battery`; жёсткие команды - только после подтверждения.
- Живой `gearport receiver slots --json` после остановки `lghub_agent`.
- Пересборка `dist\` на `0d0f1132` + `smoke-launch`.
- Скриншоты: `ui-0.1-home.png`, `ui-0.1-g502-detail.png`,
  `ui-0.1-g710-detail.png`, `ui-0.1-c310-detail.png`,
  `ui-0.1-inspector-*.png`, `ui-0.1-import-wizard.png`, `ui-0.1-manifest.png`.

## 8. Вердикт

Критерии 2 (CLI/чтение), 4 (миграция/`verify`/`rollback`), 6 (отчёты) -
закрыты. Критерии 1 (`dist\` на `0d0f1132`), 3 (скриншоты), 5 (`fmt`
красный 44, `clippy` в `openlogi-desktop` 11), 7 (MSI без WiX), 8
(живые `0xB5`/запись G710 - ручные) - частично, со списком открытых
пунктов (§6). Открытых HIGH - нет. Предыдущий срез: код всех
обязательных экранов и 8-крейневые гейты зелёные; «живая 0.1» на этом
ПК требует пересборки `dist\`, закрытия `fmt`/`clippy`-долга в
`openlogi-desktop`, скриншотов и ручного чек-листа G502 X.

## 9. Откат

`git revert <коммит волны 28>` (этот файл + `0.1-release.md`).