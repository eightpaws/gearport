# Приёмка 0.2.1 - acceptance-0.2.1

Дата: 29.12.2026 (RTZ 2, UTC+03).
База: `develop` = `65da99cd` (`docs: fix game-mode frame wording and
relative build paths (wave36 review)`), он же HEAD ветки `wave38/w7`;
worktree `D:\work\gearport-wt\w7`.
Сборка и тесты - только `D:\work\gearport\cargo-msvc.cmd`
(`stable-x86_64-pc-windows-msvc`). Код не менялся; этот файл -
единственное изменение дерева.

Основание: `docs/reports/0.2.1-release.md` (состав выпуска), отчёты
волны 37 (`0.2-guard-journal-v.md`, `0.2-mic-json.md`,
`0.2-receiver-slots-hint.md`, `0.2-advice-ui-polish.md`,
`0.3-legacy-parsers.md`, `0.3-litra-keypad.md`) и повторный прогон
гейтов на `65da99cd` (§3).

Диапазон 0.2.1 в истории: `fa1ee02d` (`fmt: cargo fmt --all (0.2
gate)`) .. `65da99cd`. Коммиты волны 37 (без merge):
`97f1ceeb` (guard-journal-v-winget), `184c9b46` (receiver-slots-hint),
`c274a4b5` (docs-0.2.1), `fcbc1ca0` (review-wave36),
`b849a4b4` (advice-ui-polish), `e3100374` (mic-json),
`b69cc7c1` (legacy-0.3-parsers), `9e168ad9` (litra-keypad-detect),
`65da99cd` (фиксы по ревю wave36).

## 1. Состав 0.2.1 по факту HEAD

| № | Пункт | Статус | Факты на `65da99cd` | Отчёт |
|---|---|---|---|---|
| 1 | Guard: версия журнала | ВЫПОЛНЕНО | `guard-journal.json` несёт `version` (`JOURNAL_VERSION = 1`, `crates/openlogi-cli/src/cmd/guard.rs:26`); `validate` сверяет версию EXACT-до построения политики и отката; журнал чужой версии отклоняется сообщением с обеими версиями; `save` пишет только `JOURNAL_VERSION`. Тест `journal_load_rejects_a_foreign_version` в `openlogi-cli` | wave37/w1 `97f1ceeb`; `0.2-guard-journal-v.md` |
| 2 | `mic list --json` | ВЫПОЛНЕНО | Флаг `--json` у `mic list` (`crates/openlogi-cli/src/cmd/mic.rs:80`); стабильная схема `schema_version: 1`, `count`, `private_suppressed`, `endpoints[]` (`name`, `id`, `default`, `volume_pct`, `muted`, `state`); `name`/`id` маскируются той же `SerialPolicy`, что и text-режим; `null` при отсутствии ответа эндпоинта (не `0`/`false`); `run()` разнесён на чистые `endpoint_json`/`list_json`, сериализация тестируется без MMDevice; 3 новых теста; живой прогон на хосте - 13 эндпоинтов, валидный JSON | wave37/w2 `e3100374`; `0.2-mic-json.md` |
| 3 | `receiver slots`: подсказка | ВЫПОЛНЕНО | `discover_receivers()` возвращает `(Vec<ReceiverReport>, Vec<ReceiverProblem>)`; `ProblemKind::Busy` / `Unreadable`; `ReceiverProblem::hint()` - текст про остановку Logi G HUB (`lghub`) для `Busy` (`crates/openlogi-cli/src/cmd/receiver.rs:288`); `slots_json()` - `problems[]` (`name`, `product_id` hex, `kind`, `hint`) + сводный `hint` (`null` без проблем); прежние поля схемы не изменены; 3 теста | wave37/w3 `184c9b46`; `0.2-receiver-slots-hint.md` |
| 4 | Advice UI: поиск | ВЫПОЛНЕНО | `features/advice.rs`: `filter_cards` - чистая фильтрация (регистронезависимая подстрока по теме/вопросу/ответу/шагам/слагу устройства/источнику; пустой запрос - все карточки); поле ввода `control_input` + `InputState` как единый источник запроса; три пустых состояния (ошибка базы / нет советов / нет совпадений + кнопка сброса); ключи `advice_search`, `advice_search_reset`, `advice_none_found` во всех 24 каталогах `openlogi-ui/locales`; тесты в `features/advice.rs` и `features/inspector.rs` | wave37/w4 `b849a4b4`; `0.2-advice-ui-polish.md` |
| 5 | Legacy 0.3: каркас + парсеры | ВЫПОЛНЕНО (с оговорками) | `gearport-legacy` - модуль `legacy` (`mod.rs` + `g600.rs`): `LegacyDevice::confirmed()` (только G600), `parse_frame` - типизированный G600-парсер (`G600ReportId` `0xf0`/`0xf3`-`0xf5`, `OnboardProfile` ровно 154 байта), для неподтверждённых устройств (G110/G500/G602/G700) - `LegacyError::UnconfirmedDevice`; фикстура `fixtures/raw-hid/legacy-0.3/records.json`, спека `docs/specs/legacy-0.3.md`; интеграционный тест `tests/fixture_parsers.rs`; QA-стенд `gearport-qa::legacy_skeleton` проходит. Оговорки: содержимое байтов G600 не декодировано (нет записанных репортов), G110/G500/G700 - `detect` не выдаёт, G602 - только ресивер `046d:c537`, устройство `[hypothesis]` | wave37/w5 `b69cc7c1`; `0.3-legacy-parsers.md`, `0.3-legacy-start.md` |
| 6 | Litra/Keypad: detect + категория инвентаря | ВЫПОЛНЕНО (каркас) | `openlogi-device-registry::category`: `Category::{Light, Keypad}`, `detect(vendor, product)` - lookup по `LITRA_DEVICES`/`find_keypad` (таблицы - единственный источник); `LitraModel::name()`; `HidOnlyProduct.kind` в `openlogi-device::inventory::hid_only`; `HidppDeviceType::IlluminationLight` -> `DeviceKind::Light` в `mappings`; фикстура `fixtures/raw-hid/litra-keypad-0.3/records.json` (3 подтверждённые + 1 `[hypothesis]`-заглушка, ноль байт); спека `docs/specs/litra-keypad-0.3.md`; тесты в `category.rs`, `hid_only.rs`, `mappings.rs`, `gearport-qa::litra_keypad_skeleton` (4). Штатно `ProgrammableController` остаётся `Unknown` | wave37/w6 `9e168ad9`; `0.3-litra-keypad.md` |

Итог: все шесть пунктов 0.2.1 реализованы на HEAD и покрыты тестами
(номера в §3). Пункты 5-6 - каркас с честными `[hypothesis]`/`Unknown`,
новый протокольный контент - по данным репозитория, без выдуманных
байт.

## 2. Ссылки на отчёты

- `docs/reports/0.2.1-release.md` - состав выпуска 0.2.1 (таблица
  артефактов - плейсхолдер, заполняется волной сборки).
- `docs/reports/acceptance-0.2.md` - приёмка 0.2 (базовый выпуск
  линии, формат и методика этой приёмки).
- Волна 37: `0.2-guard-journal-v.md`, `0.2-mic-json.md`,
  `0.2-receiver-slots-hint.md`, `0.2-advice-ui-polish.md`,
  `0.3-legacy-parsers.md`, `0.3-litra-keypad.md`,
  `wave36-review.md` (ревю wave36 + фиксы `65da99cd`).
- Базовые 0.2: `0.2-release.md`, `0.2-gates.md`,
  `0.2-gates-final.md`, `0.2-package.md`, `0.2-guard-registry.md`,
  `0.2-guard-cli.md`, `0.2-live-read.md`, `0.2-ui-advice.md`,
  `0.2-advice-base.md`, `0.2-advice-content.md`, `0.2-advice-qa.md`.

## 3. Тесты и гейты - повторный прогон на `65da99cd`

Команды (29.12.2026, `D:\work\gearport\cargo-msvc.cmd`):

- `cargo fmt --all -- --check` - **exit 1**, 9 дифф-блоков:
  `gearport-legacy/src/legacy/g600.rs` (3),
  `gearport-legacy/tests/fixture_parsers.rs` (3),
  `openlogi-cli/src/cmd/receiver.rs` (3). Формат-гейт КРАСНЫЙ:
  ветки `wave37/w3` (`receiver-slots-hint`) и `wave37/w5`
  (`legacy-0.3-parsers`) принесли файлы без `cargo fmt`; волна 37
  формата не перезапускала (в отчётах `0.2-receiver-slots-hint.md` и
  `0.3-legacy-parsers.md` `fmt --check` не заявлен как пройденный
  после правок). Требуется `cargo fmt --all` + повторный гейт
  (правка формата - не изменение логики, но по правилу волны 38 код
  не трогался; вынесено в открытые пункты §5).
- `cargo clippy --workspace --all-targets -- -D warnings` - **exit 0**,
  0 предупреждений (единственное замечание - манифест-предупреждение
  `openlogi-ui` про неиспользуемые зависимости, не блокирует).
- `cargo test --workspace --no-fail-fast` - 65 целей с `test
  result`: 63 `ok`, 2 `FAILED`:
  - `openlogi-overlay --bin`: 72 passed, **4 failed** - заголовки
    окон брендируются как `Gearport ...` (локали), тесты сравнивают
    с `OpenLogi ...`; те же 4 падения, что и на `de3e5218`
    (`acceptance-0.2.md` §6), крейт в 0.2/0.2.1 не менялся.
  - `xtask --bin`: 200 passed, **3 failed** - `checkout_version_bump`
    (2 теста: temp-репо, `git commit` отклоняется глобальным хуком
    `core.hooksPath` - окружение хоста, не код) и
    `a_dev_bundle_fails_production_verification` (сообщение об
    ошибке не проходит проверку теста); `xtask/src` в 0.2/0.2.1 не
    менялся; те же 3 падения, что и в `acceptance-0.2.md` §6.
  - `openlogi-flow --test quic_protocol`: в общем батче снова
    «could not execute process ... (never executed), os error 2»
    (артефакт сборки, не код); одиночный повтор - **19 passed, 0
    failed**.

Ключевые крейты 0.2.1 на этом прогоне (0 failed):

| Крейт | Результат |
|---|---|
| `openlogi-cli` | 418 passed |
| `gearport-legacy` | 106 lib + 5 `decode_corrupt` + 3 `fixture_parsers` + 3 `replay` (2 живых `#[ignore]`) |
| `gearport-qa` | 35 + 3 + 3 + 3 + 4 `legacy_skeleton` + 4 `litra_keypad_skeleton` |
| `openlogi-device-registry` | 35 passed |
| `openlogi-device` | 909 passed |
| `openlogi-desktop` | 1013 passed |
| `openlogi-hid` | 70 passed |
| `openlogi-agent-core` | 969 passed |
| `openlogi-ipc` | 11 lib + 41 `wire_format` (IPC/golden-тесты не задеты: `HidOnlyProduct` по проводам не едет) |

Doc-тесты: все `ok` (`openlogi_hook` - 1 passed; `hidpp`/`hidpp-derive`
- по 1 `#[ignore]`).

## 4. Что вошло в 0.2.1 - сводно

Точечный выпуск рабочей линии 0.2 (рабочее имя 0.2.1; версия в
`Cargo.toml` - `0.9.0`, форк-наследие):

1. `guard`: журнал политик версионирован (`version`, EXACT-сверка до
   политика/отката).
2. `mic list --json`: стабильная JSON-схема, маскирование приватных
   полей общей `SerialPolicy`.
3. `receiver slots`: `problems[]` + сводный `hint` (занятый G HUB,
   нечитаемый ресивер) - пустой результат больше не выглядит как
   «нет ресиверов».
4. UI «Советы»: поиск по вкомпилированной базе `gearport-advice`
   (поле ввода, сброс, три пустых состояния, 24 локали).
5. Legacy 0.3: каркас `gearport-legacy`, типизированный парсер G600,
   отказ неподтверждённых устройств, фикстуры, спека.
6. Litra/Keypad: каркас `category` (категория + имя из таблиц),
   `kind` в инвентаре, `IlluminationLight -> Light`, фикстура,
   спека.

Документационная обвязка: `CHANGELOG.md` `[0.2.1]` + `[Unreleased]`,
`README-GEARPORT.md` («0.2.1 - что нового»), `0.2.1-release.md`.

Замечание (не блокер): в `CHANGELOG.md` `mic list --json` и справка
`guard status` продублированы в `[Unreleased]` и `[0.2.1]` -
унификация при следующем документационном проходе.

## 5. Открытые пункты

1. **Формат-гейт красный** (см. §3): `cargo fmt --all` + повтор
   `fmt --all -- --check` - отдельная задача волны, код 0.2.1 не
   менялся по правилу приёмки.
2. **Winget - плейсхолдеры**: `packaging/winget/EightPaws.Gearport.yaml`
   - `InstallerSha256` (64 нуля) и `InstallerUrl` (ветка `v0.2.0`)
   остаются плейсхолдерами до первой публичной выкладки артефакта
   (`0.2-guard-journal-v.md` §M2, `0.2-package.md` §8); `/passive` ->
   `/quiet` уже применены. Сабмит в `microsoft/winget-pkgs` - вручную.
3. **Артефакты 0.2.1 не собраны**: таблица в `0.2.1-release.md` -
   плейсхолдер (волна сборки); `dist\` содержит артефакты 0.2.0.
4. **MSI**: WiX на ПК отсутствует - не собран (фиксировано в
   `0.2-package.md` §1).
5. **Живое железо - только по подтверждению владельца** (как и в
   `acceptance-0.2.md` §5): в 0.2.1 живьём проверялись только чтение
   (`mic list --json` - 13 эндпоинтов, `guard status`,
   `receiver slots`); запись (`apply --confirm`, `receiver pair/
   unpair --confirm`, `mic volume/mute --confirm`) и чистая VM - не
   выполнялись.
6. **Legacy 0.3**: содержимое G600 не декодировано (нужен
   USBPcap-захват `0xf0`/`0xf3`-`0xf5`); G700/G602/G110/G500 - без
   подтверждённых данных, парсер намеренно отказывает.

## 6. Чем проверено (сводка)

- Повторный прогон всех гейтов на `65da99cd` (29.12.2026) - §3;
  логи полные - вне репозитория (`%TEMP%\clippy-full.log`,
  `%TEMP%\test-full.log`).
- Факты кода проверены точечно на HEAD: `guard.rs` (`JOURNAL_VERSION`),
  `mic.rs` (`--json`, `endpoint_json`), `receiver.rs` (`ProblemKind`,
  `hint`), `features/advice.rs` (`filter_cards`),
  `gearport-legacy/src/legacy/{mod,g600}.rs`,
  `openlogi-device-registry/src/category.rs`,
  `fixtures/raw-hid/{legacy-0.3,litra-keypad-0.3}/records.json`,
  `docs/specs/{legacy-0.3,litra-keypad-0.3}.md`,
  `packaging/winget/EightPaws.Gearport.yaml` (плейсхолдеры).
- число тестов сверено с прогоном §3, не с отчётами волн (расхождение
  между `412` из `0.3-litra-keypad.md` и `418` на HEAD - рост после
  волны, не регрессия).

Откат: `git revert` коммита `wave38: acceptance-0.2.1`.