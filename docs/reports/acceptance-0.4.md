# приёмка 0.1.0

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w2`, ветка
`wave45/w2`, ХЕД `8f9c3e54` (merge wave44: wave44/w6 -
ui-light-keypad-inspector). Рабочее дерево до правки этого отчёта чистое.
Сборка и тесты - только `D:\work\gearport\cargo-msvc.cmd`
(`stable-x86_64-pc-windows-msvc`, rustc/clippy 1.101.0). Код не менялся.

Все счётчики тестов - из волновых отчётов в `docs/reports/` (файлы и
строки приведены в разделе 1 и 3), пере-прогон не выполнен: задача
приёмки - зафиксировать факты этой волны, а не воспроизвести их.

## 1. Что вошло в 0.1.0

| Область | Что вошло | Отчёт |
|---|---|---|
| Options+: синтетика + тесты | Фикстура `crates/gearport-migrate/tests/fixtures/optionsplus/` (`cfg.json` + `profiles\prof-work.json`) в фактической схеме адаптера (`options_plus` читает JSON, не SQLite - расхождение с буквальной формулировкой задокументировано в отчёте, раздел 2); 5 интеграционных тестов `options_plus_fixture.rs` (форма плана, детект, пустой файл, битые данные, read-only - без `settings.db`/`-wal`/`-shm`); прогон CLI `options-plus plan/detect` (exit 0 / `NotInstalled` exit 2). Ваморк `wave44/w1` | `0.1.0-optionsplus-synthetic.md` |
| Linux cross-check | `cargo-msvc.cmd check --target x86_64-unknown-linux-gnu`: чистые `gearport-core`, `device-registry`, `hidpp`, `device`, `hook`, `inject`, `hid` (Linux-ветки evdev/uinput), `ipc`, `permissions`, `guard`, `legacy`, `advice`; полный `--workspace` блокируется на C-зависимостях `ring` (нет `x86_64-linux-gnu-gcc`) и `v4l2-sys-mit` (нет `libclang`). Ваморк `wave44/w2` | `0.1.0-linux-build.md` |
| ARM64 check | Таргет `aarch64-pc-windows-msvc` установлен (`rustup target add --toolchain stable-x86_64-pc-windows-msvc`, exit 0; без `--toolchain` уходит в gnu-тулчейн - зафиксировано). Частичная проверка: 19 крейтов без `ring`-цепочек - `check` exit 0 (45.11s). Полный workspace блокирует `ring v0.17.14` (нет `clang`, нет MSVC ARM64-компилятора). Нативный x64 не сломан. Ваморк `wave44/w3` | `0.1.0-arm64-check.md` |
| advice: `--topic` / поиск / JSON | `gearport-advice/src/search.rs`: `split_words`/`item_has_words`/`by_words` (владелец слова-поиска). `gearport-cli/src/cmd/advice.rs`: `--topic <TOPIC>` (с запросом и сам по себе), слово-поиск по `topic`/`q`/`a`, `query` необязателен, JSON-схема v2 (`schema_version`, `query`, `count`, `matched_devices`, `private_suppressed`, `topic_filter`, `items[]` с `question`/`answer`), хелп со всеми шестью устройствами и `--topic`, ошибки без «пустого успеха». Ваморк `wave44/w5` | `0.1.0-advice-cli.md` |
| UI: инспектор Light/Keypad | `gearport-desktop/Cargo.toml`: `gearport-device-registry` в `[dependencies]` (чистые таблицы, контракт «desktop не трогает HID» не нарушен); `features/inspector.rs`: `usb_ids`, `InspectorFamily` из `category::detect`, строки «Категория/Семейство/Подтверждение» (`Light -> Подтверждено · HID++ 0x1990 Illumination`, `Keypad -> Только план · DryRun`, для вне таблиц - «Нет вердикта»); i18n в 24 локалях (`ru.toml` переведён, parity-тест зелёный); 7 тестов инспектора, фильтр `inspector` - 27 passed. Ваморк `wave44/w6` | `0.1.0-ui-light-keypad.md` |
| Гейты 0.1.0 | `fmt --all -- --check` - exit 0 (с контрольной пробой: сломанный формат даёт exit 1); `clippy --all-targets -- -D warnings` - 7/7 крейтов зоны (cli, desktop, advice, migrate, legacy, guard, device-registry) exit 0, 0 предупреждений (с контрольной пробой). Правки не потребовались. Ваморк `wave44/w8` | `0.1.0-gates.md` |
| Документация 0.1.0 | `README-GEARPORT.md`: тег `0.1.0` - фактические реквизиты (аннотированный, `2e521ac5`, тэггер `Anton`, время 1798545567), хеши артефакта пересверены, предупреждение о расхождении зипа (`14b500ac`) и тега (`2e521ac5`), раздел «0.1.0 - состояние команд» сверен с `cmd.rs`. `docs/USAGE.md` / `docs/CONFIGURATION.md`: `gearport advice QUERY` (алиас `help`), поиск, `--topic`, JSON v2, раздел «0.1.0: команды и `config.toml`» (рабочий контур не пишет/читает `config.toml`), исправлена опечатка. Ваморк `wave44/w7` | `0.1.0-progress.md` |

## 2. Тесты - реальные счётчики (из отчётов)

| Крейт | Счётчик | Источник |
|---|---|---|
| `gearport-desktop` (bin) | 1020 passed, 0 failed | `0.1.0-ui-light-keypad.md` (после 1018 до волны), `wave40-review.md`, `acceptance-0.1.0.md` |
| `gearport-cli` (lib, bin) | 441 passed, 0 failed | `0.1.0-advice-cli.md` (гейт `test -p gearport-cli -p gearport-advice`) |
| `gearport-migrate` (lib, bin) | 125 passed, 0 failed (+5 интеграционных `options_plus_fixture.rs`, все зелёные) | `0.1.0-optionsplus-synthetic.md` |
| `gearport-legacy` (lib) | 123 passed, 0 failed; интеграционные 5+6+6+3 (+2 ignored) | `0.1.0-legacy-final.md`, `wave42-review.md` |
| `gearport-advice` (lib) | 19 passed, 0 failed | `0.1.0-advice-cli.md` (17 до волны + `by_words_requires_every_word_in_one_item`) |
| `gearport-guard` (lib) | 17 passed, 0 failed | `72h-final.md`, `acceptance-0-3.md` (без изменений с 0.1.0) |

Сводный гейт `0.1.0-gates.md`: `git status` чист, `fmt --check` и 7/7
`clippy -D warnings` - зелёные. Инспектор-фильтр (`test -p gearport-desktop
--bin gearport-desktop inspector`): 27 passed, 0 failed
(`0.1.0-ui-light-keypad.md`).

## 3. Реальное состояние верификации (что можно воспроизвести)

Факты этой приёмки - из файлов репозитория, все пути проверены
`grep`/`read_file` на `8f9c3e54`:

- `packaging/winget/EightPaws.Gearport.yaml:33,36` - `InstallerSha256`
  = 64 нолей (плейсхолдеры), `:5,23` - `PackageVersion: 0.1.0`,
  URL/версии - под замену на фактический артефакт.
- `0.1.0-arm64-check.md` раздел 1 - исходная ошибка
  `E0463: can't find crate for core/std` (нет `rust-std-aarch64`);
  раздел 3 - `ring` падает на `cc-rs: failed to find tool "clang"`;
  раздел 4 - 19 крейтов `check` pass.
- `0.1.0-linux-build.md` - `ring`: `failed to find tool
  "x86_64-linux-gnu-gcc"`; `v4l2-sys-mit`: `libclang.dll` не найден.
- Счётчики из раздела 2 - строки `passed, 0 failed` в указанных файлах.

## 4. Ограничения (открытые пункты)

1. **Linux заблокирован C-зависимостями.** `x86_64-unknown-linux-gnu`
   `check` проходит для 11+ чистых крейтов, но полный `--workspace`
   не проходит: `ring v0.17.14` требует `x86_64-linux-gnu-gcc`,
   `v4l2-sys-mit` - `libclang` (только из `gearport-camera`,
   Linux-фича V4L2). Причина - среда (кросс-C/LLVM-тулчейн на
   Windows-хосте), не код; кратеры-потребители: `gearport-cli`,
   `gearport-agent`, `gearport-desktop`, `gearport-flow`,
   `gearport-agent-core`, `gearport`, `xtask`.
2. **ARM64: полный check/lint не прошёл.** Таргет установлен, но
   `rust-std` отсутствовал (исходная ошибка), а для C-зависимостей
   нужен ARM64-компилятор (VS MSVC v143 ARM64 build tools или
   LLVM/clang) + `link.exe` для линковки. Проверены 19 крейтов без
   `ring`-цепочки; Rust-код крейтов с `ring` неподтверждён
   (`0.1.0-arm64-check.md`, разделы 3-4, 6).
3. **Winget - плейсхолдеры.** `EightPaws.Gearport.yaml`: `InstallerSha256`
   - 64 ноля (обе архитектуры), `PackageVersion`/`InstallerUrl` -
   0.1.0; заполняется при первой публичной загрузке в winget-pkgs,
   не этой волной.
4. **Железо - только с владельцем.** Litra/Keypad: запись не
   подтверждена на реальном устройстве (в репозитории нет USB-захвата;
   `0x1990 Illumination` - на скриптованных фонарях, DECISIONS
   2026-10); G710 `leds`/`profile`/`remap` - USBPcap-эталон до
   продакшна; `g710_control`/`g710_live` - ignored без устройства.
   Любая живая проверка - шаг с владельцем железа.
5. VM-прогон guard-сценария (из 0.1.0) - тоже только с чистой Windows VM.

## 5. Верификация этой приёмки

- HEAD `8f9c3e54`, ветка `wave45/w2`; рабочее дерево до правки этого
  отчёта - чистое (`git status --short` пусто).
- Все факты разделов 1-3 - из Отчётов волны в `docs/reports/`
  (`0.1.0-optionsplus-synthetic`, `0.1.0-linux-build`, `0.1.0-arm64-check`,
  `0.1.0-advice-cli`, `0.1.0-ui-light-keypad`, `0.1.0-gates`,
  `0.1.0-progress`) и `packaging/winget/EightPaws.Gearport.yaml`;
  цитаты проверены чтением файлов на этом ХЕДе.
- Код, `Cargo.toml` и пайплайны этой волной не изменялись; изменён
  только этот отчёт. Коммит: `wave45: acceptance-0.1.0`.