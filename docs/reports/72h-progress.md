# 72 часа прогресс: 0.1.0 / 0.1.0 / 0.1.0

Дата: 29.12.2026 (RTZ 2, UTC+03). Worktree `D:\work\gearport-wt\w7`,
ветка `wave42/w7`, хед `14b500ac` (`fix(cli): light detect accepts
0x prefix and decimal USB ids (wave40 review H-1)`). Сводный отчёт по
волнам 33-41 и релизам 0.1.0 / 0.1.0 / 0.1.0; код не менялся,
единственный файл - этот отчёт. Сборка/тесты - только
`D:\work\gearport\cargo-msvc.cmd` (`cargo 1.101.0`,
`stable-x86_64-pc-windows-msvc`).

Терминология релизов: рабочие имена 0.1.0 / 0.1.0 / 0.1.0; версия
в `Cargo.toml`/`CHANGELOG.md` - `0.1.0` (форк-наследие, как зафиксировано
в `0.1.0-release.md`). Реестр тегов (проверено `git tag -l` /
`git for-each-ref`, 29.12): три аннотированных тега, теггер
`Anton <anton@korovin.info>`, все созданы 29.12:

| Тег | Коммит | Время (RTZ2) |
|---|---|---|
| `0.1.0` | `fa1ee02d` (fmt: cargo fmt --all, 0.1.0 gate) | 11:11 |
| `0.1.0` | `7482ef8f` (merge wave38b: wave38b/w6) | 12:47 |
| `0.1.0` | `14b500ac` (хед волны 41, H-1-фикс) | 14:15 |

Примечание: отчёты `0.1.0-release.md` §4 и `0.1.0-release.md` зафиксировали
«тег не создавался» на момент написания; фактически теги созданы позже,
в тот же день (время в таблице). Все ветки волн - локальные, не пушились.

## 1. Что сделано

### 1.1. Релиз 0.1.0 (волны 33-36)

- Батарея: модель здоровья в `gearport-core` (`battery_health.rs`) +
  `gearport battery health` (CLI); ast-grep-гард на единый источник
  вердикта.
- G710+: 7-байтный write-кадр игрового режима `0x0305` (живой
  GET-ответ 8-байтный,.decoder принимает оба), запись с верификацией
  и откатом (pre-state), IPC-запрос/обработчик агента.
- Receiver: живой `pair`/`unpair` (C547) с `--confirm`-гейтом;
  `receiver slots`.
- §12 Guard: Windows-бэкенд реестра (антиавтоустановка),
  `gearport guard` статус/применение/откат; политика `0x046d`.
- Миграция: живой путь `gearport migrate` (apply, откат по
  `manifest.json`, `sha256`-верификация), адаптер импорта Logi
  Options+ (detect/plan).
- UI: именованные пер-приложенческие профили, макросы
  (`MAX_STEPS`/`MAX_DELAY_MS`), экран настроек G502 X LS.
- Упаковка: `packaging/winget/` (`EightPaws.Gearport` 0.1.0),
  `scripts/package-release-0.1.0.cmd`; `dist\gearport-0.1.0.zip` собран
  и проверен (волна 36, `478cbff2`): 4 исполняемых файла +
  `MANIFEST.txt` + сайдкар; хеши независимо пересчитаны.
  Подробности: `0.1.0-release.md`, `0.1.0-package.md`, `0.1.0-gates-final.md`.

### 1.2. Релиз 0.1.0 (волны 37-38)

Точечный выпуск поверх 0.1.0 (по `acceptance-0.1.0.md`): журнал
политик версионирован (`JOURNAL_VERSION = 1`); `mic list --json`
(`schema_version: 1`, маскирование `SerialPolicy`, `null` вместо
`0`/`false`); `receiver slots` с `problems[]`/`hint`; поиск в Advice
UI (вкомпилированная база, 24 локали); каркас `gearport-legacy`
(типизированный G600-парсер, отказ `UnconfirmedDevice`);
Litra/Keypad: `Category::{Light, Keypad}`, `IlluminationLight ->
DeviceKind::Light`. Волна 38: упаковка `dist\gearport-0.1.0.zip`
(хед `65da99cd`), `0.1.0-legacy-more.md`, `0.1.0-litra-control.md`
(вердикт: Litra Glow/Beam управление подтверждено, `0x1990` +
raw-фолбэк), `0.1.0-unix-audit.md` (11 unix-warnings исправлены,
linux/darwin/windows - check+clippy зелёные), `0.1.0-upstream-prep.md`.

### 1.3. Релиз 0.1.0 (волны 39-41)

Волна 39 (хед `04c01084`; `wave39-review.md`):
- CI-workflow `.github/workflows/windows-x64.yml` (автономный
  Windows x64-гейт, зеркалиит `ci.yml`; `0.1.0-arm64-ci.md` - попытка
  сборки `aarch64-pc-windows-msvc` упала на общих зависимостях,
  таргет не установлен).
- WP9-остаток: `host_arch()` (`platform/os.rs`) вместо
  `std::env::consts::ARCH`; #2915 закрыт рантайм-детектом,
  остальное - ждут железа/апстрима (`0.1.0-wp9-remain.md`).
- `gearport-legacy`: G600/litras - больше досье и тестов
  (`0.1.0-legacy-more-2.md`), правило «ни одного неподтверждённого
  байта» соблюдено.
- `scripts/guard-vm-check.ps1` (read-only `dump`/`compare` для
  сценария чистой ВМ) - проверен на живой машине (`0.1.0-guard-vm-scenario.md`).
- Единственный сбой локального фулл-прогона (`gearport-flow`:
  слинкованный тест-`.exe` пропадает) - окружение (антивирус),
  не код; изолированные `-p`-прогоны и CI - зелёные.

Волна 40 (хед `b9da9769`; `wave40-review.md`):
- Advice 20+: все 6 файлов `gearport-advice/data/*.json` - 20-21
  ответ каждый; вкомпилированы, схема AC3 не менялась
  (`0.1.0-advice-20.md`).
- `light detect --vid/--pid` в CLI (`0.1.0-litra-keypad-3.md`);
  секции Light/Keypad в UI (`0.1.0-ui-light-keypad.md`); досье
  `legacy-spec-advance`; демо-скрипт `scripts/demo-dry-run.cmd`
  (`0.1.0-demo.md`); живая проверка Options+ - `NotInstalled`
  (`0.1.0-optionsplus-live.md`); полные тесты воркспейса
  (`0.1.0-workspace-tests.md`: 67 бинарников, 2 красных
  предсуществующих - `gearport-overlay`, `xtask`).
- Ревью нашло H-1: `light detect` документировал `0x`-префикс и
  десятичный ввод, но парсер принимал только голую шестнадцатерицу.

Волна 41 (хед `14b500ac` = тег `0.1.0`):
- H-1 исправлен (`14b500ac`): `parse_hex_u16` принимает `0x`/`0X`,
  голую шестнадцатерицу и десятиdecimal; тесты покрывают все случаи.
- Релиз 0.1.0 собран (`0.1.0-release.md`, `0.1.0-release-verify.md`,
  worktree w1, хед `b9da9769`): `scripts/package-release-0.1.0.cmd`
  (RC=0) - `dist\gearport-0.1.0.zip` 35 251 312 байт,
  `0EDDF7890BE3D77F...DACAB5B6`, сайдкар; 7 записей в зипе,
  `SHA256SUMS.txt`; хеши независимо пересчитаны (Python `hashlib`),
  распаковка сверена; смоук GUI (ALIVE, заголовок «Gearport») и
  `devices --json` (RC=0, `source: agent`, `count: 4`,
  `private_suppressed: true`).
- Финальные гейты (`0.1.0-gates-final.md`, волна 41/w6):
  `fmt --all -- --check` - exit 0; `clippy -D warnings` - 8/8 крейтов
  exit 0. Формат-гейт, красный на хедах 0.1.0/0.1.0/0.1.0-старт
  (9 дифф-блоков), закрыт.
- Приёмка (`acceptance-0.1.0.md`, волна 41/w2): точечные тесты -
  все зелёные: `gearport-desktop` 1020, `gearport-cli` 423,
  `gearport-device` 909, `gearport-legacy` 120 + 5+6+6+3,
  `gearport-qa` 58, `gearport-migrate` 125, `gearport-guard` 17,
  `gearport-advice` 17 - все 0 failed.
- Черновик PR-нарезки в апстрим (`0.1.0-pr-draft.md`, 7 PR); PR не
  открывался, ветки не пушились.

### 1.4. Советы / Q&A и батарея (сквозные линии)

- `gearport-advice`: вкомпилированная база, жёсткая валидация;
  QA-политика: неподтверждённое -> `source: 'проверить'`;
  к 0.1.0 все 6 файлов 20-21 ответ.
- UI «Советы»: карточки с превью, поиск/фильтры, три пустых
  состояния, 24 локали.
- Батарея: `gearport-core::battery_health` (единый источник),
  `gearport battery health`, панель в инспеторе; в `devices --json`
  `battery`/`firmware` - `null` при спящем устройстве.

## 2. Чем проверено

### 2.1. Гейты (сводка)

| Гейт | `478cbff2` (0.1.0) | `65da99cd` (0.1.0) | `14b500ac` (HEAD, 0.1.0) |
|---|---|---|---|
| `fmt --all -- --check` | exit 1 (14 блоков) | exit 1 (9 блоков) | **exit 0** (прогон 29.12, `/tmp/fmt-72h.log`, 0 `Diff in`) |
| `clippy --all-targets -D warnings` | exit 0 (workspace) | exit 0 (workspace) | 8/8 крейтов волн 41 (`0.1.0-gates-final.md`) |
| `test --workspace` | кроме задокументированных: `gearport-overlay` (4), `xtask` (3) | то же | 67 бинарников, те же 2 красных (предсуществующие, `0.1.0-workspace-tests.md`) |

### 2.2. Прогон этого хоста (29.12, хед `14b500ac`, `cargo-msvc.cmd`)

- `test -p gearport-cli light` - **RC=0**: 37 passed, 0 failed
  (394 filtered) - фикс H-1 жив.
- `fmt --all -- --check` - **RC=0**, 0 дифф-блоков.

### 2.3. Артефакты (проверено `git tag`, `ls dist`)

- Теги `0.1.0` / `0.1.0` / `0.1.0` - существуют (таблица выше);
  `0.1.0` указывает на хед `14b500ac`.
- Этот worktree (`w7`), `dist\`: `gearport.exe` (14 263 296),
  `gearport-agent.exe` (25 084 928), `gearport-desktop.exe`
  (44 590 592), `MANIFEST.txt` (803 байта; `commit: b9da9769
  (wave41/w7)`, `version: 0.1.0`, `lto=fat`, `codegen-units=1`).
  Зипа и `gearport-overlay.exe` в этом дереве нет.
- Релизный зип `gearport-0.1.0.zip` (35 251 312 байт,
  `0EDDF789...DACAB5B6`) собран и верифицирован в worktree `w1`;
  состав 7 записей, сайдкар, распаковка и пересчёт хешей -
  `0.1.0-release-verify.md`. Зипы 0.1.0/0.1.0 - в своих деревьях.
- `MANIFEST.txt`: без имени хоста и путей пользователя (leak-проверка
  пройдена); для бинарников `--remap-path-prefix` не применялся -
  зафиксировано в `0.1.0-release-verify.md` как известная особенность.
- Примечание: `dist\` не в git; другой worktree не может
  воспроизвести релиз из своего дерева без пересборки.

## 3. Что осталось до конца плана

1. **Litra - запись не подтверждена на железе.** `0x1990 Illumination`
   и `light on/off/brightness/temperature` проверены по скриптовым
   фикстурам/DECISIONS; живого USB-захвата Litra в репозитории нет -
   нужен физический прогон на устройстве (`0.1.0-litra-control.md`,
   `acceptance-0.1.0.md` §3.3).
2. **Legacy - подтверждение протокола.** Из пяти устройств
   (`G110`/`G500`/`G600`/`G602`/`G700`) подтверждён только G600
   (кадры `0xf0`, `0xf3`-`0xf5`, 154-байтный профиль). Остальные -
   `[hypothesis]`/`no-data`, парсер отказывает (`UnconfirmedDevice`).
   Нужен USBPcap- захват `0xf0`/`0xf3`-`0xf5` и коллекции G602
   (`0.1.0-legacy-more-2.md`, `0.1.0-legacy-spec-advance.md`).
3. **Winget/MSI.** `packaging/winget/EightPaws.Gearport.yaml` -
   плейсхолдеры (`InstallerSha256` = 64 нуля, `InstallerUrl`/
   `PackageVersion` 0.1.0); заполняются при публичной выкладке,
   сабмит в `microsoft/winget-pkgs` - вручную. MSI не собран:
   на ПК нет WiX (альтернатива - зип из `dist\`) - `0.1-msi.md`,
   `0.1.0-package.md`, `0.1.0-release.md` §4.
4. **VM-прогон.** Сценарий и `scripts/guard-vm-check.ps1` готовы и
   проверены read-only на живой машине; чистой Windows VM нет,
   `guard apply --confirm` (права администратора) в VM не выполнялся
   (`0.1.0-guard-vm-scenario.md`, `acceptance-0.1.0.md` §3.2).
5. **ARM64.** Таргет `aarch64-pc-windows-msvc` не установлен ни в
   одном тулчейне; `check --target aarch64-pc-windows-msvc` упал на
   общих зависимостях до кода; нужна `rustup target add` + отдельный
   проход (`0.1.0-arm64-ci.md`, `acceptance-0.1.0.md` §3.4).
6. Прочее (не блокер): Upstream-PR не открыт (нарезка
   `0.1.0-pr-draft.md`); G502 X LS в спячке (`battery: null`, слот
   C547 `online: false`) - разбудить и пройти
   `docs/specs/g502x-live-checklist.md`; падение `gearport-flow` в
   локальном фулл-прогане - окружение (антивирус), не код.

### Ручные шаги (владелец)

Из `acceptance-0.1.0.md` §5, `0.1.0-release.md` §5:
1. WiX/MSI - установить и собрать (опционально, зип - альтернатива).
2. Winget-плейсхолдеры - заменить при первой публичной выкладке.
3. Разбудить G502 X LS - живой чек-лист `battery`/`firmware`.
4. Остановить `lghub_agent` - живой `receiver slots`/`pair`;
   G710 - живая запись только по подтверждению.
5. C310/микрофон - живой `camera set`, `mic volume|mute --confirm`.
6. Litra/Keypad - подключить устройства, прогнать `gearport light`.

## 4. Ссылки

- Релизы и приёмки: `0.1.0-release.md`, `0.1.0-gates-final.md`,
  `0.1.0-package.md`, `0.1.0-release.md`, `0.1.0-release-verify.md`,
  `acceptance-0.1.0.md`, `acceptance-0.1.0.md`, `0.1.0-release.md`,
  `0.1.0-release-verify.md`, `acceptance-0.1.0.md`, `0.1.0-verification.md`.
- Волны 33-41 (ревью): `wave33-review.md` ... `wave40-review.md`.
- Волна 39: `0.1.0-arm64-ci.md`, `0.1.0-wp9-remain.md`,
  `0.1.0-guard-vm-scenario.md`, `0.1.0-legacy-more-2.md`, `0.1.0-gates.md`.
- Волна 40: `0.1.0-advice-20.md`, `0.1.0-litra-keypad-3.md`,
  `0.1.0-ui-light-keypad.md`, `0.1.0-legacy-spec-advance.md`,
  `0.1.0-demo.md`, `0.1.0-optionsplus-live.md`, `0.1.0-workspace-tests.md`.
- Волна 41: `0.1.0-gates-final.md`, `0.1.0-pr-draft.md`, H-1-фикс
  `14b500ac`.
- Советса/Q&A: `0.1.0-advice-base.md`, `0.1.0-advice-content.md`,
  `0.1.0-advice-qa.md`, `0.1.0-ui-advice.md`.
- Батарея: `0.1.0-battery-health.md`, `0.1.0-battery-cli.md`.
- Спеки: `docs/specs/{legacy-0.1.0,litra-keypad-0.1.0,g710-*,migrate-
  contract,receiver-pairing-protocol,vendor-autoinstall-block}.md`.
- Карта: `docs/GEARPORT-CODE-MAP.md`, `README-GEARPORT.md`.

Откат: `git revert` коммита этой волны (единственное изменение -
этот файл).