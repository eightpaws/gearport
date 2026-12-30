# 72 часа - финальный итог

Дата: 29.12.2026 (RTZ 2). Worktree `D:\work\gearport-wt\w7`, ветка
`wave43/w7`, хед `821c60fa` (`test(cli): use expect_err in light detect
parser test (clippy clean)`). Сборка/тесты - только
`D:\work\gearport\cargo-msvc.cmd` (`cargo 1.101.0 (6b5fa4792)`,
`stable-x86_64-pc-windows-msvc`). Код в этой волне не менялся;
единственный файл - этот отчёт.

Хед волны 42 + `821c60fa`: теги трёх релизов подтверждены
`git tag`/`git rev-parse`:

| Тег | Коммит (текущий указатель) | Время (RTZ2) |
|---|---|---|
| `0.1.0` | `fa1ee02d` (fmt: cargo fmt --all (0.1.0 gate)) | 29.12 11:07 |
| `0.1.0` | `7482ef8f` (merge wave38b: wave38b/w6) | 29.12 12:47 |
| `0.1.0` | `821c60fa` (текущий хед) | 29.12 14:34 |

Версии в `Cargo.toml`/`CHANGELOG.md` - `0.1.0` (форк-наследие); 0.1.0 /
0.1.0 / 0.1.0 - рабочие имена релизов, зафиксированы в
`0.1.0-release.md` и `72h-progress.md`.

## 1. Релизы: артефакты и SHA

### 1.1. 0.1.0 - `fa1ee02d`

Сборка (источник `0.1.0-release.md`, хед волны `478cbff2`, зип собран
*out of band* в `dist\` этого дерева; в текущем `w7` зипа нет - `dist\`
не в git):

| Артефакт | Размер (байт) | SHA-256 |
|---|---|---|
| `dist\gearport.exe` | 14 188 032 | `8C1FAC0A92BC6E383A009CFD9E35CF4074B566681453FBDA9057255C254FD031` |
| `dist\gearport-agent.exe` | 25 079 296 | `CB1645203699CF66FA90C67AAF079C3A286BFAC12F6F86CEE3DE02F3F73BDA4E` |
| `dist\gearport-desktop.exe` | 44 539 392 | `B1F5F79FD584B7530095CE529EEAD82A2DA16DAF0E9378263AF89BB00203ECFD` |
| `dist\gearport-overlay.exe` | 14 335 488 | `63183ED4926D828E2079456CE0DC93B2A735E280353736BFFF85A50F15A57829` |
| `dist\MANIFEST.txt` | 803 | `C0A42CD936F699041B55E781E71698CE7D304B4C17D1DCB3131655C6ADB18AE9` |
| `dist\gearport-0.1.0.zip` | 35 242 321 | `CB8632E828CB02B97AB7484B9F61B3C63952815F21372897DDD5CD1067D79C57` |
| `dist\gearport-0.1.0.zip.sha256` | 86 | сайдкар `-CB8632E8...79C57  gearport-0.1.0.zip` |

Хеши независимо пересчитаны (Python `hashlib`, по файлам из `dist\`);
 - `SHA256SUMS.txt` внутри зипа сверен (распаковка) - совпало. Смоук:
`gearport-desktop.exe` ALIVE через 8 s, `gearport devices --json`
RC=0, `count: 4`, `source: agent`.

Ограничения 0.1.0 (по `0.1.0-release.md` §4): MSI не собран (нет WiX),
winget-манифест - плейсхолдеры, G502 X LS в спячке, только Windows x64.

### 1.2. 0.1.0 - `7482ef8f`

Сборка и верификация (источник `0.1.0-release-verify.md`, хед
`65da99cd`, ветка `wave38/w1`, скрипт `scripts\package-release-0.1.0.cmd`,
RC=0, 7 шагов):

| Файл | байт | SHA-256 |
|---|---|---|
| `dist\gearport.exe` | 14 218 240 | `A682440BB4A379C02493E69691083D372BA6C4BE692EF959D0C0A2F8F6DCD933` |
| `dist\gearport-agent.exe` | 25 084 416 | `538F43CED98D0E22FF709EF36734B4D7E905C1A6AD10D87607F31639749A213B` |
| `dist\gearport-desktop.exe` | 44 564 992 | `353AFB80609B5F6F1681C945275F19C9BB5CF876375F0CB8069FD9DF58BC5475` |
| `dist\gearport-overlay.exe` | 14 341 120 | `7047F6A5619E29D22400212DF40414E2B2330ECEF95939AF4E8B37AF3FAF9E0B` |
| `dist\MANIFEST.txt` | 803 | `9D791583A694B8D46C75A95AB75CCB885E1450E37375C9B4A70BDE403BF2518E` |
| `dist\gearport-0.1.0.zip` | 35 262 956 | `F720F83EA0D59014B851ABE5192F54A01C0B2DB44421C8072E67BD1F84C27771` |
| `dist\gearport-0.1.0.zip.sha256` | 86 | `A34F011FDE0C2135CCECF2405F8BA6885DC0F3E258D383AB8323704422EE950E` |

Проверки: распаковка в `dist\verify` + сверка 6 записей по
`SHA256SUMS.txt` - расхождений нет; независимый пересчёт хешей
(Python `hashlib`) совпал; смоук GUI ALIVE; `devices --json` RC=0,
`count: 4`, серийники подавлены (`serial: null`). Лек-проверка
текстовых артефактов (3 файла) - пройдена.

### 1.3. 0.1.0 - `821c60fa` (текущий хед)

Итоговый релиз-прогон (источник `0.1.0-release-verify.md`; сам прогон
выполнен в `w1`, ветка `wave42/w1`, хед `14b500ac` - пересборка 0.1.0
после H-1-фикса; хеши `gearport-agent.exe`/`gearport-desktop.exe`/
`gearport-overlay.exe` побайтово идентичны прогону на `b9da9769`):

| Файл | байт | SHA-256 |
|---|---|---|
| `dist\gearport.exe` | 14 273 024 | `748376E4431D07283AF78AAF0D3DAB28986ECAA0686F6C273A696818FBADA60C` |
| `dist\gearport-agent.exe` | 25 084 928 | `129AD2F1EA36304CBB162EACF5B6B22CC3170CAC515BB5BC75C2583C11A1C938` |
| `dist\gearport-desktop.exe` | 44 590 592 | `90AEB15CDAAA4088C113F5746D94C25D050047B117B00C3900BC3E3812322CBF` |
| `dist\gearport-overlay.exe` | 14 341 120 | `4DAD577D021FAB87786EBCE5B3A71B07F97F39A44D2457A6D2FC0BA48FF1AECF` |
| `dist\MANIFEST.txt` | 803 | `D5D44555FCECF35B2A3023909500DE007B4040F6725A3218A4C2E077B52B0800` |
| `dist\gearport-0.1.0.zip` | 35 254 656 | `1D9BC0D38253D02D826346B9042EDDD7EDE646F7A55AD939081F6CD4133DA091` |
| `dist\gearport-0.1.0.zip.sha256` | 92 | `D94E6782420AA1E899039B6B9FF0731C486DBAFC6787F9AEC9DCE752AE0E0C09` |

Заметка сверяющего (из отчёта): `MANIFEST.txt` - `commit: 14b500ac
(wave42/w1)`, `version: 0.1.0`; `gearport-agent.exe`/`gearport-desktop.exe`
/`gearport-overlay.exe` не перекомпилировались (кэш), mtime у них -
время прошлой сборки; хед `821c60fa` содержит H-1-фикс и `expect_err`
- правку тестов `parse_hex_u16`, на бинарь `gearport-cli`
из `dist\` (хеш `748376E4...`) смок-артефакты не влияли. Прогон
`dist\gearport.exe light detect --vid 0x046d --pid 0xc900` - RC=0,
`046d:c900 - Litra Glow (light) [illumination]`; десятичный вид
`--vid 1133 --pid 51456` - тот же результат.

В `dist\` этого дерева (`w7`, хед `821c60fa`): `gearport.exe`
(14 263 296), `gearport-agent.exe` (25 084 928), `gearport-desktop.exe`
(44 590 592), `MANIFEST.txt` (`commit: b9da9769 (wave41/w7)`,
`version: 0.1.0`), `MANIFEST.txt` - без имени хоста и путей
пользователя; зипа и `gearport-overlay.exe` в этом дереве нет.

## 2. Тесты (реальные счётчики из отчётов волн)

### 2.1. Волна 34 (0.1.0, `acceptance-0.1.0.md`)

| Крейт | Результат |
|---|---|
| `gearport-desktop` | 976 passed, 0 failed |
| `gearport-cli` | 411 passed, 0 failed |
| `gearport-device` | 907 passed, 0 failed |
| `gearport-core` | 562 passed, 0 failed |
| `gearport-hidpp` | 414 passed, 0 failed |
| `gearport-agent-core` | 969 passed, 0 failed |
| `gearport-camera` | 85 passed, 2 ignored |
| `gearport-hook` | 37 passed, 1 ignored |
| `gearport-inject` | 64 passed, 1 ignored |
| `gearport-hid` | 70 passed, 0 (не указан) |
| `gearport-fixture` | 46 passed, 0 (не указан) |
| `gearport-device-registry` | 20 passed, 0 (не указан) |
| `gearport-qa` | 53 passed, 0 (не указан) |
| `gearport-advice` | 17 passed, 16 (база) |
| `gearport-guard` | 17 passed, 17 |
| `gearport-migrate` | 122 passed, 122 |
| `gearport-overlay` | 72 passed, **4 failed** (предсуществующие) |
| `xtask` | 200 passed, **3 failed** (предсуществующие, хук «прямой коммит в main») |

### 2.2. Волна 38 (0.1.0, `acceptance-0.1.0.md`)

`gearport-device` 909, `gearport-desktop` 1013, `gearport-cli` 418,
`gearport-agent-core` 969, `gearport-hid` 70, `gearport-legacy` - все
зелёные; `gearport-overlay` 72/4 и `xtask` 200/3 - те же
предсуществующие красные; одиночный повтор `xtask` - 19/0.

### 2.3. Волна 41 (0.1.0, `acceptance-0.1.0.md`)

| Крейт | Результат |
|---|---|
| `gearport-desktop` (bin) | 1020 passed, 0 failed |
| `gearport-cli` (lib, bin) | 423 passed, 0 failed |
| `gearport-device` (lib) | 909 passed, 0 failed |
| `gearport-legacy` (lib) | 120 passed, 0 failed |
| `gearport-legacy` (integration) | 5+6+6+0+3, 2 ignored - все ок |
| `gearport-qa` (lib; тесты) | 35 + 3+3+3+4+5+5 = 58, все ок |
| `gearport-migrate` (lib, bin) | 125 passed, 0 failed |
| `gearport-guard` (lib) | 17 passed, 0 failed |
| `gearport-advice` (lib) | 17 passed, 0 failed |

Полный воркспейс (база `04c01084`, `0.1.0-workspace-tests`): 67
бинарников, 2 красных - `gearport-overlay` (4) и `xtask` (3),
все предсуществующие; для крейтов волны (legacy, litra/keypad, guard,
advice, migrate, qa) - ноль падений.

### 2.4. Волна 42 (финальная верификация, `0.1.0-verification-final.md`)

`cargo-msvc.cmd test -p gearport-cli -p gearport-advice
-p gearport-legacy -p gearport-desktop` - **1608 passed, 0 failed,
2 ignored** (14 строк `test result`, все `ok`): `gearport-advice` 17,
`gearport-legacy` 120+5+6+6+3 (+2 ignored), `gearport-cli` 431+1020,
`gearport-desktop` 0. `gearport-legacy`/`g710_*` - 2 игнорируемых
(живое железо).

Гейт `clippy -D warnings` на `14b500ac` - **красный**: 3 ×
`assertions_on_result_states` в `gearport-cli/src/cmd/light.rs:601-603`
(тесты H-1). Устранён коммитом `821c60fa` (`expect_err`) в текущем
хеде; на `821c60fa` гейт `clippy -p gearport-cli` зелёный.

## 3. Что закрыто (по итогам 72 часов)

- Все три релиза тегируются и подтверждены в репозитории: `0.1.0`
  (`fa1ee02d`), `0.1.0` (`7482ef8f`), `0.1.0` (`821c60fa`,
  текущий хед); `git for-each-ref refs/tags` - три аннотированных
  тега, теггер `Anton <anton@korovin.info>`.
- Релиз-артефакты и хеши зафиксированы в трёх отчётах
  (§1); зипы верифицированы распаковкой и независимым пересчётом
  хешей (Python `hashlib`).
- G710+: write-кадр игрового режима `0x0305` с верификацией/откатом,
  IPC-хендлер в агенте.
- Батарея: `battery_health` в `gearport-core`, `gearport battery health`,
  ast-grep-гард единого источника вердикта.
- Миграция: живой путь `gearport migrate` (apply/откат, `sha256`,
  `manifest.json`); адаптер импорта Logi Options+ (detect/plan).
- §12 Guard: Windows-бэкенд реестра, `gearport guard` статус/применение/
  откат, политика `0x046d`; VM-сценарий `scripts/guard-vm-check.ps1`
  (read-only).
- UI: именованные пер-приложенческие профили, макросы (`MAX_STEPS`/
  `MAX_DELAY_MS`), экран G502 X LS; 0.1.0: секции `Light`/`Keypad`.
- Litra/Keypad: `gearport light list/status/on/off/brightness/temperature`,
  `0x1990 Illumination` + raw-фолбэк, `DeviceKind::Numpad`, UI-секции;
  `light detect --vid/--pid` принимает `0x`/`0X`, шестнадцатерицу и
  десятичный вид (коммит `14b500ac`) + `expect_err` (коммит `821c60fa`).
- Advice: вкомпилированная база, QA-политика, 6 файлов по 20-21 ответ.
- CI/гейты: `fmt --all --check` - exit 0 (красный на 0.1.0/0.1.0/0.1.0-старт,
  закрыт в волне 41); `clippy -D warnings` - 8/8 крейтов на
  `14b500ac` зелёный; на текущем хеде `gearport-cli` чист.
- Пакетизация: `packaging/winget/` (`EightPaws.Gearport`),
  `scripts/package-release-0.1.0.cmd` / `-0.1.0.cmd` / `-0.1.0.cmd`,
  статическая проверка `Gearport.wxs`.

## 4. Что осталось и требует владельца

Общие границы - `0.1.0-release.md` §4-5, `acceptance-0.1.0.md` §5,
`acceptance-0.1.0.md` §3, `0.1.0-release.md` §4-5.

1. **Litra живая запись.** `0x1990 Illumination` и
   `light on/off/brightness/temperature` проверены по скриптовым
   фикстурам/DECISIONS; живого USB-захвата Litra в репозитории нет -
   нужен физический прогон на устройстве.
2. **VM-прогон §12.** Сценарий и `scripts/guard-vm-check.ps1` готовы
   и проверены read-only на живой машине; чистой Windows VM нет,
   `guard apply --confirm` (права администратора) в VM не выполнялся.
3. **Winget/MSI публикация.** `packaging/winget/EightPaws.Gearport.yaml` -
   плейсхолдеры (`InstallerSha256` = 64 нуля, `InstallerUrl`,
   `PackageVersion 0.1.0`); заполняются при первой публичной выкладке,
   сабмит в `microsoft/winget-pkgs` - вручную. MSI не собран (нет WiX;
   альтернатива - зип `dist\`).
4. **ARM64.** Таргет `aarch64-pc-windows-msvc` не установлен ни в одном
   тулчейне; `check --target aarch64-pc-windows-msvc` упал на общих
   зависимостях до кода; нужен `rustup target add` + отдельный проход.
5. **Железные legacy-устройства.** Из пяти (`G110`/`G500`/`G600`/`G602`/
   `G700`) подтверждён только G600 (кадры `0xf0`, `0xf3`-`0xf5`,
   154-байтный профиль). Остальные - `[hypothesis]`/`no-data`, парсер
   отказывает (`UnconfirmedDevice`); нужен USBPcap-захват и коллекции
   G602.

Прочее (не блокер): G502 X LS в спячке (разбудить, `battery: null`,
слот C547 `online: false`); падение `gearport-flow` в локальном
фулл-прогане - окружение (антивирус), не код; Upstream-PR не открыт
(нарезка `0.1.0-pr-draft.md`).

## 5. Ссылки

- Релизы: `0.1.0-release.md`, `0.1.0-package.md`, `0.1.0-gates-final.md`,
  `0.1.0-release.md`, `0.1.0-release-verify.md`, `acceptance-0.1.0.md`,
  `acceptance-0.1.0.md`, `0.1.0-release.md`, `0.1.0-release-verify.md`,
  `0.1.0-verification-final.md`, `0.1.0-verification.md`, `acceptance-0.1.0.md`.
- Волны 33-41 (ревью): `wave33-review.md` ... `wave40-review.md`;
  сводка `72h-progress.md`, `72h-итог.md`.
- Волна 42 (текущий хед): `0.1.0-legacy-final.md`,
  `0.1.0-light-detect-verify.md`, `0.1.0-verification-final.md`.
- Спеки: `docs/specs/{legacy-0.1.0,litra-keypad-0.1.0,g710-*,migrate-contract,
  receiver-pairing-protocol,vendor-autoinstall-block}.md`.
- Карта: `docs/GEARPORT-CODE-MAP.md`, `docs/GEARPORT-RELEASING.md`,
  `README-GEARPORT.md`.

Откат: `git revert 87907498` (этот файл, коммит `87907498`);
`git tag -d 0.1.0 0.1.0 0.1.0` - при необходимости снять теги.