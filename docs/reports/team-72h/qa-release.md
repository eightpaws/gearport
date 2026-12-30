# QA и релиз-инженерия: обзор 72 часов, 0.1.x

Дата: 29.12.2026 23:50 МСК. Worktree `D:\work\gearport-wt\w7`, ветка `wave53/w7`,
HEAD `47a72c34` (merge wave51: wave51/w5). Роль: QA/релиз. Код не менялся,
сборка не запускалась, отчёт только.

Источники: `plan-72h-0.1.x.md` (владелец), `docs/reports/bugs-summary.md`,
`wave50-triage.md`, `msi-autoupdate-status.md`, `72h-итог.md`,
`hw-g710-live.md`, `hw-g710-write.md`, `hw-g710-live-proof.md`,
`plan-72h-review.md`, `plan-72h-review-2.md`, `scripts/build-release.cmd`,
`scripts/package-msi.cmd`, `scripts/publish-release.cmd`,
`scripts/e2e-migrate.cmd`, `scripts/guard-vm-check.ps1`,
`packaging/windows/Gearport.wxs`, `.github/workflows/release.yml`,
`crates/gearport-qa`, `fixtures/`, `Cargo.toml` (версия `0.1.0`).

## 1. Что уже покрыто тестами, фикстурами и моками

### 1.1. Фактические числа (по `#[test]` в дереве, справочно)

| Крейт | Тестов | Что закрывает |
|---|---|---|
| `gearport-cli` | 474 | команды, включая `g710` (11), `receiver` (35), `migrate` (70), `guard` |
| `gearport-device` | 909 | HID++-слой, `ReceiverSimulator`, pairing plans |
| `gearport-agent-core` | 971 | оркестрация агента, G710-обработчики (`g710.rs`), pairing-стадии |
| `gearport-desktop` | 731 | GPUI: `updater` (4), `import_wizard` (10), настройки, экраны |
| `gearport-core` | 571 | TOML-конфиг, бренд `brand.rs` |
| `gearport-migrate` | 148 | песочница, бэкапы, `rollback_manifest` |
| `gearport-legacy` | 151 | G710 decode/encode/writer, `SimulatedDevice` |
| `gearport-qa` | 63 | replay фикстур, `differential`, `fuzz`, `corrupt_replay` |
| `gearport-guard` | 23 | политика блокировки автоустановки вендора, журнал |
| `gearport-hook` / `gearport-inject` | 239 / 188 | хук/инъекция |

Число - грубый ориентир по `grep`-подсчёту, не прогон; перед релизом зафиксировать
полный `cargo test` в лог (см. §2.4).

### 1.2. Фикстуры

- `fixtures/devices/` - 21 образец (включая `g710-001`, `g502-x-lightspeed-001`,
  `mx-*`), каждый с `manifest.json`, `profile.json`, набором `cases/`
  (dpi, backlight, battery, smartshift, reprogrammable-controls...).
  Строго верифицируется тестами `fixture::verify` и
  `gearport-qa/fixture_manifests.rs`.
- `fixtures/raw-hid/` - `g710-001` (кадры из спеков; игровой режим
  подтверждён живой машиной, остальное - документированные гипотезы
  до USBPcap), `legacy-0.1.0`, `litra-keypad-0.1.0`.
- Покрытие фикстурами: CLI-операции, агент (injected backend), mock/IPC
  (реальные RPC-хендлеры), desktop (`apply_agent_snapshot`) - см. `fixtures/README.md`.

### 1.3. Моки

- `gearport-agent-mock` - стоковый агент с консолью управления (stdin),
  профилем на устройства, тесты `corpus.rs`, `flow_pairing.rs`.
- `ReceiverSimulator` в `gearport-device` - симуляция отказов слотов
  (`SimulatorReject`), тесты pairing-планов.
- `SimulatedDevice` в `gearport-legacy/writer.rs` - симулятор G710 для
  записи/верификации/отката без железа.
- Фикстуры + `gearport-qa` replay - детерминированный прогон без хоста.

### 1.4. Что уже проверено живым (исторические доказательства)

- G710+ чтение: `hw-g710-live.md` (read-only, кадры, фича 6/8/9).
- G710+ запись: `hw-g710-write.md` (бэкап, запись, read-back, откат),
  `hw-g710-live-proof.md` (обратимый прогон `gearport g710 --yes`).
- Импорт: живой e2e-конвейер `72h-D-w2b` (реальный G HUB-план,
  122/122 записей, `settings.db` не менялся).
- Автообновление: `msi-autoupdate-status.md` - живой переход `0.1.0 -> 0.1.0`
  на ПК владельца (MSI скачан, `apply.cmd`, перезапуск, `--version` = 0.1.0).
- Гейты волн 49-51: миграция 141+5, cli 464, desktop 1036, agent 98+40,
  guard 19 (по `bugs-summary.md`).

## 2. Дыры в покрытии (по состоянию на `47a72c34`)

### 2.1. G710+ (клавиатура владельца)

- протокол открыт частично: игровой режим подтверждён живьём, но
  `LED M1-M3/M-R`, яркость (фича 8 отвечает дефолтом прошивки),
  переназначение и зеркалирование G1-G6 - гипотезы до USBPcap
  (`fixtures/raw-hid/g710-001/records.json`, `g710-protocol.md`).
- GUI-панели G710+ в `gearport-desktop` нет: в `features/` нет G710-модуля;
  `home/unified.rs` только классифицирует запись как клавиатуру.
  Живая запись сейчас доступна только через CLI `gearport g710`.
- В `gearport-agent-mock` нет профиля G710 (`c24d` не встречается):
  mock не прогоняет G710-сценарии в GUI-цыклах ночью.
- Зависимый риск из `wave50-triage`: вердикт `NotTrusted` для фичи 8
  (яркость) - авторитет только `BacklightCache`; без USBPcap это не
  закрыть.

### 2.2. Vendor disable (отключение G HUB/LGS)

- `gearport guard` блокирует автоустановку софта производителя
  (ключи реестра, журнал, откат) - это НЕ то же, что "отключить
  автозапуск/процессы/службы".
- Команды "остановить/вернуть G HUB" в `gearport-cli` не нашёл;
  в `guard.rs` - только политика реестра. Открытый риск: пункт 5 плана
  (отключение/возврат вендора) пока не имеет явного владельца в коде;
  самая простая форма - `guard apply/rollback` + ручная рекомендация.
- `guard-LOW-1..6` открыты, часть (`DenyDeviceIDs` `REG_DWORD` vs
  `REG_MULTI_SZ`, `Retroactive=1` при пустом `--deny`) требует чистой ВМ.

### 2.3. Ресиверы

- Протокол и план покрыты (`ReceiverSimulator`, `gearport-device`
  909 тестов, CLI `receiver` 35 тестов, `flow_pairing` в mock).
- Живое сопряжение/отвязка занятого слота на реальном ресивере -
  не проверялось (в `hw-matrix-status.md` - пусто); приглашает к
  дневному блоку с владельцем.
- GUI: `unpair_failed.rs` в desktop есть, но полного UX сопряжения
  в GUI-панели спектрально не покрыт тестами (`home/detail`).

### 2.4. Updater

- Движок семвер-сравнение: `latest.version > current_version`
  (`gpui-updater-core/engine.rs:196-206`) - см. §4.2 про `0.1.0 < 0.1.0`.
- `engine_updater` канал уже исправлен в `75092e2a` (beta ->
  `include_prereleases`) - проверить тестом на `develop`.
- Итоговый `check`-тест на реальный `eightpaws/gearport` ( "/",
  /`?per_page=30`) - только через `update_repo_defaults_to_the_fork_...`
  и живой прогон; на ВМ без сети не воспроизвести.

### 2.5. GUI

- 731 тестов, но панель(G710), живой импорт-визард (10 тестов) и
  ресивер-UX тонко покрыты; `import_wizard` ошибается сырым
  i18n-ключом (закрыто в `75092e2a`, но живой прогон не сделан).
- UI-бюджеты (старт <= 3.0 с, кадр <= 200 мс, RAM <= 150 МБ) не
  замерены; `perf-0.1.x.md` не создан - всё в бюджетах крапится
  на замеры на ПК владельца (§3.3).

### 2.6. Свежие находки (из `wave50-triage`, на `47a72c34`)

- Открыто 9 x P3 (w6-1/2/3, w7-1/2, LOW-2/3/5/6) - ни одна не блокирует
  0.1, но триаж просит закрыть или явно перенести с причиной.
- `migrate-INFO-9` (код 1 вне контракта) - открыт.

## 3. Стратегия тестирования на 72 часа

Принцип: всё, что não требует железа, делать ночью на ВМ/фикстурах;
всё, что требует владельца и железа - только в дневные окна C/F/I
(план так и требует).

### 3.1. Ночью (без железа, без владельца)

Порядок (каждый пункт - лог + RC):

1. Фикстуры/реплей: `cargo test -p gearport-qa`,
   `cargo test -p gearport-cli fixture::verify`,
   `cargo test -p gearport-fixture --features fs`.
2. Device-моки: `cargo test -p gearport-device` (SimulatorReject,
   `ReceiverSimulator`), `cargo test -p gearport-agent-core` (pairing).
3. Migrate с теневой копии: `scripts/e2e-migrate.cmd` (уже есть;
   реальная песочница, бэкапы, `migrate verify`, `migrate rollback`,
   `settings.db` не меняется).
4. GUI-моки: `gearport-agent-mock` + `cargo run -p gearport-desktop`,
   сценарии: старт/остановка агента, `Settings` -> `Updates`,
   `ImportWizard` (синтетический `corpus`-профиль), `capture-ui.ps1`
   для скриншотов. G710 в моке не покрыт - зафиксировать как дыру
   (§2.1), не блокировать.
5. Чистая ВМ (Windows, отдельный профиль/пользователь):
   - установка `dist/gearport-<ver>-windows-x86_64.msi`;
   - первый запуск, `About` = 0.1.x, свои ссылки;
   - `gearport.exe --version`;
   - `scripts/guard-vm-check.ps1 dump` / `compare` (для guard-LOW);
   - `msiexec /x` - чистое удаление (см. §4.3);
   - обновление `0.1.0 -> 0.1.0` (после §4.2, когда земля на месте).

### 3.2. Днём (с владельцем и железом)

Только дневные окна C/F/I (план §5). Обязательный минимум входа в
дневной блок: устройство подключено, `gearport devices` видит все,
`gearport g710 status` RC=0.

1. G710+: USBPcap-план (§7 `g710-protocol.md`, 15-20 мин),
   затем живой прогон `game mode`, `LED`, ` яркость` (если
   фича 8 подтверждена), `G-клавиша remap`, `--yes` + `--rollback`.
   Фиксировать RC и байты в `docs/reports/`.
2. Ресивер: `pair`/`unpair` на занятом слоте; при сомнении -
   только `--dry-run` и readonly-заметка (план §8).
3. Vendor: `guard apply --confirm` + `rollback`, проверка через
   `guard-vm-check.ps1 compare` (на VM), на ПК - только `status`.
4. Импорт: живой `migrate detect/plan/apply` на реальном G HUB/LGS
   с бэкапом; `e2e-migrate.cmd` как референс.

### 3.3. Как фиксировать фактические числа

- Каждое измерение - в `docs/reports/perf-0.1.x.md` (план §3):
  дата, команда, дельта, вывод.
- Тесты: полный прогон в лог
  `cargo test --workspace --exclude gearport-desktop` + отдельно
  `cargo test -p gearport-desktop` (полный прогон; логи в
  `docs/reports/wave5x-gate.log`).
- Бюджет §3 плана: старт <= 3.0 с (`GEARPORT_PERF=1` +
  `scripts/perf-smoke.ps1`), отклик <= 100 мс, кадр <= 200 мс
  (ETW/WPR), idle RAM <= 150 МБ (`WorkingSet64` через
  `Get-Counter`/`tasklist`), idle CPU <= 1%.
- Правило из плана §8: без замера - не принято; если цель не
  достигнута - писать фактические числа и причину (это не провал,
  а честный отчёт).

## 4. Релиз-процесс 0.1.x

### 4.1. Текущий пайплайн (факт из `msi-autoupdate-status.md`)

- `scripts/build-release.cmd` - сборка через `D:\work\gearport\cargo-msvc.cmd`,
  staging в `dist\`, `MANIFEST.txt`, 8-секундный smoke-тест
  `gearport-desktop.exe`.
- `scripts/package-msi.cmd` - WiX v6 (портативный `D:\work\tools\wix`),
  `dist\gearport-<version>-windows-x86_64.msi` + `dist\SHA256SUMS`.
- `scripts/publish-release.cmd [--no-push]` - чистое дерево,
  сборка, тег `v<version>`, `git push origin HEAD:develop` + тег,
  `gh release create` с MSI и SHA256SUMS.

Важно: `AGENTS.md` (раздел Releases) запрещает ручные теги и
говорит, что теги создаёт `release-plz` - но это правило для апстрима
`AprilNEA/Gearport`; в этом форке `.github/workflows/release.yml`
имеет `tags-ignore: v*` (наши теги не запускают апстрим-пайплайн),
а публикация идёт скриптом `publish-release.cmd`. Для 0.1.x
используем скрипт; расхождение с AGENTS.md - зафиксировать в
`docs/DEVELOPMENT.md` (задача, не блокировка).

### 4.2. ГЛАВНЫЙ РИСК: `0.1.0 < 0.1.0` (семвер)

- `gpui-updater-core/engine.rs`: `check()` отдаёт релиз, только если
  `latest.version > current_version` (строго больше, семвер).
- GitHub `/releases/latest` отдаёт последний НЕ-prerelease по дате
  создания, но сравнение всё равно семверное.
- Следствие: ПК владельца на `0.1.0` НЕ получит `0.1.0` автоматически
  (`0.1.0 < 0.1.0`) - апдейтер молчит. После ręчной установки `0.1.0`
  переходы `0.1.0 -> 0.1.2 -> ...` работают (`0.1.0 > 0.1.0`).

Практические варианты (решение владельца):

1. Ставим `0.1.0` ручным MSI (план, Блок A), затем `0.1.0+` -
   работает. Окно `0.1.0` вручную закрывается один раз.
2. Либо ставим версию `0.1.0` "мостовую", чтобы автообновление
   само уводило с `0.1.0`, и уже с ней - `0.1.0`. Сложнее и
   требует изменения версий в `Cargo.toml`.

Рекомендация: вариант 1 (просто), но обязательно прописать в
инструкции приёмаке "вручную переустановить поверх 0.1.0" и
"обновления начнут работать со второго релиза".

### 4.3. MSI `MajorUpgrade` - риск падения при `0.1.0` поверх `0.1.0`

`packaging/windows/Gearport.wxs:59`:
`<MajorUpgrade AllowSameVersionUpgrades="yes" DowngradeErrorMessage="..." />`

- `AllowSameVersionUpgrades="yes"` - не наша проблема.
- Но при установке `0.1.0` поверх `0.1.0` Windows Installer
  считает это DOWNGRADE, а `DowngradeErrorMessage` сработает и
  установка отвалится, если нет `AllowDowngrades="yes"` или
  `msiexec /i ... REINSTALL=ALL` / принудительного кода.

`AllowDowngrades` в `Gearport.wxs` не найдён. Значит Блок A
Шаг "ручная установка 0.1.0 поверх 0.1.0" с высокой вероятностью
упадёт с "A newer version of Gearport is already installed".
Митигация (до релиза, по приоритету):

1. Добавить в `Gearport.wxs` `AllowDowngrades="yes"` (одна строка),
   пересобрать, проверить на ВМ: установка `0.1.0` поверх `0.1.0`
   молча, RC=0.
2. Либо: `msiexec /x {ProductCode}` (снять 0.1.0) затем `0.1.0`.
3. Либо в `publish-release.cmd`/`package-msi.cmd` прописать
   `MAJORUPGRADE`- свойство.

Это P0 для Блока A; без решения Блок A встанет.

### 4.4. Чистая установка/удаление (ВМ)

- Установка: `msiexec /i gearport-0.1.0-windows-x86_64.msi`
  (или двойной клик) - peruser, в `%LOCALAPPDATA%\Programs\Gearport`.
- Проверка: `About` = 0.1.x, `gearport.exe --version`,
  значок в трее, свой бренд (`brand.rs` - пока ведёт на
  `AprilNEA/Gearport`; ребрендинг в Блоке A).
- Удаление: `msiexec /x {ProductCode}`; проверить, что
  `%LOCALAPPDATA%\Programs\Gearport` и `HKCU\...\Run`
  (`Autostart`) очищены; `guard-vm-check.ps1 compare` - ключи
  реестра не изменились (если `guard` не применялся).
- Автозапуск: по `msi-autoupdate-status.md` агент сам пишет
  `HKCU Run` после первого запуска - убрать при удалении.

### 4.5. Откат

- Релизы GitHub неизменяемы (`AGENTS.md`): нельзя перевыпустить
  `v0.1.0`; откат = новый тег `v0.1.0` с фиксом, не правка старого.
- На ПК: автообновление всегда вперёд по семверу; откат на
  `0.1.0` ручным MSI (или `migrate`-бэкап, если это конфиг).
- При `MajorUpgrade`: откат к `0.1.0` из `0.1.0` - это тоже
  downgrade; в `Gearport.wxs` нужен `AllowDowngrades` в любом
  случае, иначе и откат невозможен.

### 4.6. Semver-риски (сводно)

| Риск | Следствие | Митигация |
|---|---|---|
| `0.1.0 < 0.1.0` | автообновление не предложит 0.1.0 | ручная установка; `0.1.0+` работает |
| `MajorUpgrade` без `AllowDowngrades` | `0.1.0` поверх `0.1.0` упадёт | `AllowDowngrades="yes"` в `.wxs` |
| `/releases/latest` = дата, не семвер | смысл не меняет | сравнение внутри движка |
| beta-канал | `include_prereleases` уже в `75092e2a` | проверить тестом |
| теги апстрима | `release.yml tags-ignore: v*` | не трогать; только `publish-release.cmd` |

## 5. Чек-лист живой приёмки владельца (2-3 часа, без Logitech)

Условия: ПК владельца, G710+ и мышь подключены, `gearport` 0.1.x
установлен, G HUB/LGS НЕ запущен (проверено `tasklist`).

1. `gearport devices` - видит G710+ (`c24d`), мышь, ресивер; RC=0.
2. Профили/кнопки/DPI мыши: смена -> `gearport` перечитывает;
   сохранённый профиль переживает перезапуск.
3. G710+:
   - `gearport g710 status` (RC=0);
   - `game-mode` вкл/выкл -> на клавиатуре видно;
   - `leds`/`backlight` - если фича 8 подтверждена;
   - `remap` G1-G6 + `--yes` -> работает, `--rollback` откатил;
   - перезапуск -> состояние сохранено.
4. Ресивер: `pair`/`unpair --dry-run`; на занятом слоте -
   корректный отказ (`SimulatorReject`); отвязка реального слота.
5. Импорт: `migrate detect` (RC=0/2+), `migrate plan` (план),
   `migrate apply` (бэкап в `settings/`), `migrate verify`,
   `migrate rollback`.
6. Vendor: `gearport guard status`, `apply --confirm`, `rollback`;
   `guard-vm-check.ps1 compare` (на ВМ).
7. Производительность: `GEARPORT_PERF=1` старт <= 3.0 с;
   `tasklist`/`Get-Counter` RAM <= 150 МБ, CPU <= 1%;
   вкладка/панель <= 100 мс; кадр <= 200 мс (ETW/WPR).
8. Перезагрузка: после reboot автозапуск `gearport`, Logitech-
   приложение НЕ стартует; `gearport devices` снова видит всё.
9. На `About`: версия 0.1.x, ссылки `eightpaws/gearport`, свои
   иконки (после Блока A графика).
10. Фиксация багов списком; по итогам - `0.1.0` (или `0.1.2`).

## 6. Задачи QA/релиза (часы, порядок)

| # | Задача | Часы | Когда |
|---|---|---|---|
| QA-1 | Прогнать `fixture::verify` + `gearport-qa` + `gearport-fixture` (ночной лог) | 1 | ночь A |
| QA-2 | `e2e-migrate.cmd` на песочнице (RC=0, бэкапы, rollback) | 2 | ночь A/B |
| QA-3 | `gearport-agent-mock` + `gearport-desktop`: старт/остановка, `Settings`, `ImportWizard` (синтетический профиль), скриншоты `capture-ui.ps1` | 3 | ночь B/D |
| QA-4 | Чистая ВМ: установка `0.1.0` поверх `0.1.0` (решение §4.3), `About`, удаление, `guard-vm-check.ps1` | 3 | ночь B/D |
| QA-5 | Proгон `receiver`/device-моков (`ReceiverSimulator`, `SimulatorReject`, `flow_pairing`) | 2 | ночь B/D |
| QA-6 | Fix `Gearport.wxs` (`AllowDowngrades="yes"`) + ВМ-проверка `0.1.0 -> 0.1.0` | 2 | A, P0 |
| QA-7 | `publish-release.cmd --no-push` (сборка, тег `v0.1.0`, без пуша) | 1 | A |
| QA-8 | Дневной прогон G710+ с владельцем (USBPcap 15-20 мин, `game-mode`, `leds`, `backlight`, `remap`, `--rollback`) | 4 | C/F/I |
| QA-9 | Дневной прогон ресивера (pair/unpair, занятый слот) | 2 | C/F/I |
| QA-10 | Дневной прогон импорта + `e2e-migrate` на реальном G HUB/LGS | 2 | C/F |
| QA-11 | ВМ: `0.1.0 -> 0.1.0` автообновление (после QA-6) | 2 | E |
| QA-12 | Перф-замеры на ПК владельца -> `perf-0.1.x.md` (бюджеты §3) | 3 | F/I |
| QA-13 | Финальный чек-лист §5 + запись багов; `0.1.0`/`0.1.2` | 2 | I |
| QA-14 | Закрыть или перенести 9 x P3 (wave50) с причиной в `bugs-summary.md` | 2 | E/G |
| QA-15 | Обновить `AGENTS.md`/`DEVELOPMENT.md`: теги через `publish-release.cmd` (расхождение с апстримом) | 1 | H |

Итого ~33 QA-часа на 8 потоках - реально внутри 72ч, если
QA-6/P0 сделать в Блоке A (иначе Блок A встанет).

## 7. Критерии готовности 72ч (QA-взгляд)

1. `0.1.0` установлена на ПК владельца; `About` = 0.1.x; свои
   ссылки/иконки; `AllowDowngrades` решает `0.1.0 -> 0.1.0`.
2. Автообновление `0.1.0 -> 0.1.0` проверено (ВМ или ПК) с RC=0.
3. G710+ (или зафиксированный USBPcap-план + `game-mode`/`LED`
   подтверждены; спорное - заморожено с пометкой).
4. Импорт/`migrate` - бэкап/`verify`/`rollback` RC=0 на реальном
   G HUB/LGS.
5. 0 открытых HIGH/MEDIUM; P3 перенесены с причиной.
6. `perf-0.1.x.md`: старт/отклик/RAM/замеры укладываются в бюджеты
   или явно обоснованы.
7. Чек-лист §5 пройден на ПК владельца, с бэкапом и откатом.

## 8. Итог

- Покрытие: фикстуры, моки, `gearport-qa` и ~4400 тестов - сильны;
  дыры: G710-протокол без USBPcap (LED M/яркость/G-mapping),
  нет G710-панели в GUI, нет G710 в `gearport-agent-mock`,
  `vendor disable` = только `guard` (реестр), не остановка
  процессов; `perf`-бюджеты не замерены.
- Релиз: P0-блокер Блока A - `MajorUpgrade`/`0.1.0 < 0.1.0`
  (§4.3): нужен `AllowDowngrades="yes"` в `Gearport.wxs` ИЛИ
  снять `0.1.0` перед установкой `0.1.0`.
- Стратегия: ночь - фикстуры/моки/ВМ/`--no-push`; день -
  USBPcap + живой G710/ресивер/импорт с владельцем.
- Числа: каждый прогон в `docs/reports/*.md` (RC, команды, дельта);
  фактические замеры важнее формулировки "готово".

Отчёт готов к коммиту.