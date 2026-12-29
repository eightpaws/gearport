# 72 часа прогресс: 0.2 / 0.2.1 / старт 0.3

Дата: 29.12.2026 (RTZ 2, UTC+03). Worktree `D:\work\gearport-wt\w9`,
ветка `wave39/w9`, хед `413412d1` (merge wave38: wave38/w8).
Сводный отчёт по волнам 33-38; код не менялся, единственный файл -
этот отчёт. Сборка/тесты - только `D:\work\gearport\cargo-msvc.cmd`
(`cargo 1.101.0`, `stable-x86_64-pc-windows-msvc`).

Терминология релизов (как в `0.2-release.md`, `0.2.1-release.md`):
рабочие имена 0.2 / 0.2.1; версия в `Cargo.toml`/`CHANGELOG.md` -
`0.9.0` (форк-наследие). Теги не создавались (запрет: только
release-plz / `prerelease.yml`).

## 1. Что сделано

### 1.1. Релиз 0.2 (волны 33-36)

- Батарея: модель здоровья в `openlogi-core` (`battery_health.rs`) +
  `gearport battery health` в CLI (`cmd/battery.rs`); ast-grep-гард
  `core-battery-health-reading-owner` на единый источник вердикта
  (волны 33-34).
- G710+: 7-байтный write-кадр игрового режима `0x0305` (живой
  GET-ответ 8-байтный, декодер принимает оба), запись с
  верификацией и откатом (pre-state), IPC-запрос/обработчик агента,
  `PROTOCOL_VERSION` 47 -> 48 -> 49.
- Receiver: живой `pair`/`unpair` (C547) с `--confirm`-гейтом;
  `receiver slots` (волны 33, 37).
- §12 Guard: Windows-бэкенд реестра (антиавтоустановка),
  `gearport guard` статус/применение/откат; политика `0x046d`.
- Миграция: живой путь `openlogi migrate` (apply, откат по
  `manifest.json`, `sha256`-верификация, уникальные метки бэкапов,
  отклонение реальных конфиг-каталогов - фиксы по ревью волны 33),
  адаптер импорта Logi Options+ (detect/plan).
- UI: именованные пер-приложенческие профили (`NamedProfile`),
  макросы (модель + панель, лимиты `MAX_STEPS`/`MAX_DELAY_MS`),
  экран настроек G502 X Lightspeed, редактирование плана импорта.
- WP9: разбор Windows-багов апстрима (mio-патч `aa2fb046` /
  AprilNEA/OpenLogi#2863, гард курсора #2701).
- Упаковка: `packaging/winget/` (`EightPaws.Gearport` 0.2.0),
  `scripts/package-release-0.2.cmd`; `dist\` собран и проверен
  (волна 36, `478cbff2`): 4 исполняемых файла + `MANIFEST.txt` +
  `gearport-0.2.0.zip` с сайдкаром; все хеши независимо пересчитаны
  (Python `hashlib`); смоук `devices --json` (RC=0, 4 устройства,
  `private_suppressed: true`), GUI-смоук («Gearport» живёт).
  Подробности: `0.2-release.md`, `0.2-package.md`, `0.2-gates-final.md`.

### 1.2. Релиз 0.2.1 (волны 37-38)

Точечный выпуск поверх 0.2, шесть пунктов (по `acceptance-0.2.1.md`):

1. Guard: журнал политик версионирован (`JOURNAL_VERSION = 1`,
   EXACT-сверка версии до построения политики/отката; чужой
   отвергается; старые журналы читаются по политике совместимости).
2. `mic list --json`: стабильная схема (`schema_version: 1`),
   маскирование `name`/`id` общей `SerialPolicy`, `null` вместо
   `0`/`false` при отсутствии ответа.
3. `receiver slots`: `problems[]` (`Busy` -> подсказка про
   остановку LGHUB; `Unreadable`) + сводный `hint`; прежние поля
   не изменены.
4. Advice UI: поиск по вкомпилированной базе (`filter_cards`),
   поле ввода/сброс, три пустых состояния, ключи во всех 24
   локалях `openlogi-ui/locales`.
5. Legacy 0.3: каркас `gearport-legacy`, типизированный
   G600-парсер (`0xf0`, `0xf3`-`0xf5`, профиль 154 байта),
   отказ неподтверждённых (`UnconfirmedDevice`), фикстура
   `fixtures/raw-hid/legacy-0.3/records.json`, спека
   `docs/specs/legacy-0.3.md`.
6. Litra/Keypad: `Category::{Light, Keypad}` в
   `openlogi-device-registry`, `HidppDeviceType::IlluminationLight
   -> DeviceKind::Light`, фикстура `litra-keypad-0.3`, спека
   `docs/specs/litra-keypad-0.3.md`.

Волна 38 (сверх 0.2.1):
- `0.2.1-release.md` + `0.2.1-release-verify.md`: сборка и
  упаковка `dist\gearport-0.2.1.zip` (хед `65da99cd`): контрольные
  хеши в `0.2.1-release-verify.md` §2, смоук из `dist\`
  (RC=0, 4 устройства), leak-проверка текстовых артефактов встроена
  в `scripts\package-release-0.2.1.cmd`. Две ошибки скрипта
  исправлены регрессионно (двойные бэкслэши в `SHA256SUMS.txt`;
  `2>&1` в JSON- смоуке).
- `0.3-legacy-more.md`: `from_id`, `documented_frame_rules()`,
  `hypothesis()` по G110/G500/G602/G700, QA-тест
  `fixture_hypothesis_notes_agree_with_the_code`; ни одного
  неподтверждённого байта.
- `0.3-litra-control.md`: вердикт - Litra Glow/Beam управление
  подтверждено (HID++ `0x1990` + raw-фолбэк); добавлены тесты
  парсинга `light`-команд в CLI.
- `0.3-unix-audit.md`: целевая компиляция linux/darwin-таргетов
  нашла 11 unix-специфичных warning (4 `gearport-legacy`, 7
  `openlogi-camera`), все исправлены `cfg_attr + expect(
  dead_code, reason)`; linux/darwin/windows - check,
  clippy `-D warnings`, windows-тесты зелёные.
- `0.3-upstream-prep.md`: Аналитика для возможного PR в апстрим
  (5 новых крейтов, 113 M-файлов, 561 коммит впереди; нарезка из
  7 PR, риски: mio-патч, брэндинг, IPC-контракт).

### 1.3. Советы / Q&A

- `gearport-advice`: вкомпилированная база (`include_str!`, без
  сети), 6 файлов (6 -> 88 ответов), жёсткая валидация
  (`source`, `updated`, слаг, даты); QA-политика: неподтверждённое
  -> `source: 'проверить'`, формулировки без чисел
  (`0.2-advice-qa.md`: 37 из 88 с маркой «проверить»).
- CLI `gearport help <device|vid:pid> [--json]`.
- UI «Советы»: карточки с превью, поиск/фильтры/сброс, три пустых
  состояния, 24 локали (`0.2-ui-advice.md`, `0.2-advice-ui-polish.md`).

### 1.4. Батарея

- `openlogi-core::battery_health`: чистая модель (`to_percent`,
  `health_score`, `from_reading` - единый источник, гард).
- `gearport battery health` в CLI; в `devices --json`
  `battery`/`firmware` - `null` при спящем устройстве (честно).
- UI-панель батареи в инспеторе (`0.2-ui-advice-battery`).

## 2. Чем проверено

### 2.1. Гейты (сводка по хедам)

| Гейт | `478cbff2` (0.2) | `65da99cd` (0.2.1) | `413412d1` (HEAD, этот отчёт) |
|---|---|---|---|
| `fmt --all -- --check` | exit 1 (14 блоков) | exit 1 (9 блоков) | **exit 1 (9 блоков)** - прогон 29.12, `/tmp/fmt.log` |
| `clippy --workspace --all-targets -- -D warnings` | exit 0 | exit 0 | (на хедах волн - всегда 0) |
| `test --workspace` | все цели зелёные, кроме задокументированных: `openlogi-overlay` (4), `xtask` (3), `quic_protocol` (транзиент) | то же | точечный прогон зоны волны 38 - ниже |

Формат-гейт красный на всём диапазоне 0.2/0.2.1/0.3-старт -
известный процессный долг (причина - порядок мержей: ветки
возвращали файлы к непроформатированному состоянию), зафиксирован
в `acceptance-0.2.md` §6, `acceptance-0.2.1.md` §3/§5.1 и
`0.2-gates-final.md`. Лечится одним `cargo fmt --all` + повторным
гейтом; в волнах 37-38 по правилу приёмки код/формат не трогался
(правка формата - не логика, но либо код, либо отчёт; волна 39 -
кандидат на закрытие).

### 2.2. Тесты (ключевые числа, прогоны волн 37-38, `cargo-msvc.cmd`)

- `openlogi-cli` - 418 passed (`wave37-review.md`).
- `gearport-legacy` - 106 + 5 + 3 (+2 `#[ignore]` живые);
  `gearport-qa` - 35 + 3 + 3 + 4 skeleton + 4 litra-skeleton.
- `openlogi-device-registry` - 35; `openlogi-device` - 909;
  `openlogi-agent-core` - 969; `openlogi-desktop` - 1013
  (`--bins`); `openlogi-ipc` - 11 + 41 (`wire_format`).
- Целевая компиляция linux/darwin (волна 38, `0.3-unix-audit.md`):
  `check`/`clippy -D warnings` для 10 крейтов - 0 на обеих
  платформах; `openlogi-desktop`/`overlay`/`ui` на linux/macos -
  только статический аудит (GPUI требует нативный тулчейн).

### 2.3. Этот прогон (29.12, хед `413412d1`, `/tmp/test38.log`)

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-legacy
  -p gearport-qa` - **EXIT 0**: все таргеты `test result: ok`
  (0 failed), 2 `#[ignore]` (живое железо). Итого 173+ пройдено,
  падений нет.
- `fmt --all -- --check` - **EXIT 1**, 9 `Diff in`-блоков (см.
  2.1); содержимое - `gearport-legacy`/`receiver` (наследие
  волн 37).
- Репозиторий на хосте: `dist\` в `.gitignore`, артефакты волн 36
  и 38 - в своих worktrees (`w1`, `w4`), не в этом дереве.

### 2.4. Артефакты

- `dist\gearport-0.2.0.zip` + сайдкар и `dist\gearport-0.2.1.zip` +
  сайдкар: контрольные хеши в `0.2-release.md` §2 и
  `0.2.1-release-verify.md` §2; хеши независимо пересчитаны
  (Python `hashlib`), зипы верифицированы распаковкой.
- `MANIFEST.txt`: `commit`/`version`/toolchain, без имени хоста и
  путей пользователя (leak-проверка: 0 совпадений; для
  бинарников `--remap-path-prefix` не применялся - зафиксировано
  в `0.2.1-release-verify.md` §3 как известная особенность).
- Примечание: `dist\` не в git; другой worktree не может
  воспроизвести релиз из своего дерева (замечание `wave36-review.md`).

## 3. Что осталось

### 3.1. Пункты 0.3 (каркас, не поддержка)

- Legacy: содержимое байтов G600 не декодировано - нужен
  USBPcap-захват `0xf0`/`0xf3`-`0xf5` (P2 в
  `docs/specs/legacy-0.3.md`).
- G110/G500 - `no-data`; G700 - `[hypothesis]` (реестр + зонд);
  G602 - только ресивер `046d:c537`, коллекция устройства не
  зарегистрирована. Парсер намеренно отказывает на всех
  неподтверждённых.
- Litra/Keypad: только детект и категории; `ProgrammableController`
  остаётся `Unknown`; `[hypothesis]`-заглушка не подтверждена.
- Upstream-PR: нарезка `0.3-upstream-prep.md` §6 (7 пунктов) не
  отправлялась; решения по брэндингу, `repository`/`authors`,
  русской локализации - за апстримом.

### 3.2. Ручные шаги (владелец)

Из `acceptance-0.2.md` §5, `0.2-release.md` §5, `0.2.1-release.md` §3:

1. WiX/MSI: на ПК нет `.NET SDK`/WiX - MSI не собран; альтернатива
   - `dist\gearport-0.2.1.zip`; `OpenLogi.wxs` пакует `openlogi.exe`
   (без `gearport.exe`), статическая проверка пройдена.
2. Winget-плейсхолдеры: `packaging/winget/EightPaws.Gearport.yaml` -
   `InstallerSha256` (64 нуля), `InstallerUrl` (ветка `v0.2.0`),
   `PackageVersion: 0.2.0` (на 0.2.1 не обновлён). Заменить при
   первой публичной выкладке; сабмит в `microsoft/winget-pkgs` -
   вручную.
3. Гейт версии 0.2.1 в CI не заведён (замечание
   `wave37-review.md` №3).
4. Железо: G502 X LS в спячке (`battery`/`firmware` = `null`,
   слот C547 `online: false`); разбудить и пройти
   `docs/specs/g502x-live-checklist.md` §8.
5. Остановить `lghub_agent` и проверить `receiver slots`/`pair`
   живьём; `G710` - живой прогон записи только по подтверждению.
6. C310/микрофон: живой `camera set ...`, `mic volume|mute
   --confirm` (с возвратом значений).
7. Формат-гейт: `cargo fmt --all` + повтор (см. 2.1).

### 3.3. Что не проверено на этом хосте

- Чистая Windows VM (снапшот) для §12 Guard (`apply --confirm`
  требует прав администратора; на хосте не выполнялся).
- Живые записи: `g710 backup/leds/backlight/game-mode/profile/
  remap`, `receiver pair/unpair --confirm`, `mic volume/mute
  --confirm`, `camera set` - только код/тесты/dry-run; реальный
  прогон - по подтверждению владельца.
- USBPcap не установлен: эталон G710+ не снят, длина кадра записи
  (7/8) и read-back фичи 9 - по коду/тестам.
- Unix-рантайм (linux/macos): только компиляция, не запуск
  (`0.3-unix-audit.md`).
- Падения `openlogi-overlay` (4) и `xtask` (3): бренд-строки в
  тестах и хостовый `core.hooksPath`/текст ошибки; оба крейта в
  0.2/0.2.1 не менялись (`acceptance-0.2.1.md` §3).
- Идемпотентный `migrate live` не перепроверяет содержимое на
  диске; метка бэкапа - секунды (MEDIUM, `wave33-review.md`;
  фиксы `6edd8170` закрыли часть).

## 4. Ссылки

- Релизы и приёмки: `0.2-release.md`, `0.2-gates-final.md`,
  `0.2-package.md`, `0.2.1-release.md`, `0.2.1-release-verify.md`,
  `acceptance-0.2.md`, `acceptance-0.2.1.md`.
- Ревью волн 33-38: `wave33-review.md`, `wave34-review.md`,
  `wave35-review.md`, `wave36-review.md`, `wave37-review.md`.
- Советы/Q&A: `0.2-advice-base.md`, `0.2-advice-content.md`,
  `0.2-advice-qa.md`, `0.2-ui-advice.md`.
- Батарея: `0.2-battery-health.md`, `0.2-battery-cli.md`.
- Волна 38: `0.3-legacy-more.md`, `0.3-litra-control.md`,
  `0.3-unix-audit.md`, `0.3-upstream-prep.md`.
- 0.3 старт (волны 36-37): `0.3-legacy-start.md`,
  `0.3-legacy-parsers.md`, `0.3-litra-keypad.md`.
- Спеки: `docs/specs/{legacy-0.3,litra-keypad-0.3,g710-*,migrate-
  contract,receiver-pairing-protocol,vendor-autoinstall-block}.md`.
- Карта: `docs/GEARPORT-CODE-MAP.md`, `README-GEARPORT.md`.

Откат: `git revert` коммита этой волны (единственное изменение -
этот файл).