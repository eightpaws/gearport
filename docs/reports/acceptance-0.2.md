# Приёмка 0.1.0 - acceptance-0.1.0

Дата: 29.12.2026 (RTZ 2, UTC+03).
База: `develop` = `de3e5218` (`merge wave35: wave35/w10 (review wave34)`), он же
HEAD ветки `wave35b/w7`; worktree `D:\work\gearport-wt\w7`.
Сборка и тесты - только `D:\work\gearport\cargo-msvc.cmd`
(`stable-x86_64-pc-windows-msvc`, cargo 1.101.0).
Код не менялся; этот файл - единственное изменение.

Основание: `C:\Users\Greensneak\Documents\Gearport\plan-0.1.0.md` §2 (DoD 0.1.0),
§4 (ручные шаги). Источники фактов: отчёты `docs/reports/0.1.0-*.md`,
`docs/reports/hw-*.md`, ревю `wave33-review.md`, `wave34-review.md`,
`wave32-review.md`, история коммитов `f550f527..de3e5218` и повторный прогон
тестов на текущем дереве (см. §6).

Диапазон 0.1.0 в истории: `f550f527` (тег `0.1`) .. `de3e5218`, 29 коммитов
(без merge-коммитов): wave32 (8), wave33 (9), wave34 (6), wave35 (6).

## 1. Таблица DoD 0.1.0

| № | Пункт DoD (plan-0.1.0 §2) | Статус | Факты | Ссылки |
|---|---|---|---|---|
| 1 | `fmt --all -- --check` EXIT 0; `clippy -D warnings` по workspace EXIT 0; тесты всех крейтов 0 failed | ЧАСТИЧНО: `fmt` - РЕГРЕССИЯ на `de3e5218`; `clippy` - зелёный; тесты - падения вне кода 0.1.0 (см. §6) | `fmt --all -- --check` на `de3e5218` (29.12.2026, повторный прогон) - **exit 1**, 14 дифф-блоков в `gearport-advice/src/lib.rs`, `gearport-migrate/src/{live,rollback_manifest}.rs`; `clippy --workspace --all-targets -- -D warnings` на `de3e5218` - **exit 0**, 0 предупреждений; тесты 33 таргета `0 failed`, 2 таргета с падениями вне кода 0.1.0 (детали - §6) | `ad084298` (`gates-fmt-clippy`) - на нём `fmt`/`clippy` были exit 0; на текущем дереве `fmt` снова красный: мерж `063730a7` (wave35/w10) не сохранил формат `lib.rs`/`live.rs` из `ad084298` (в диффе `ad084298..063730a7` - откат этих файлов к непроформатированному состоянию); `0.1.0-gates.md`; §6 |
| 2 | `guard status/apply/rollback`: dry-run по умолчанию, запись только с `--confirm`, бэкап значений, журнал JSON, откат возвращает исходные значения; тесты на абстракции реестра; отчёт по сценарию чистой VM (живой прогон - если VM есть) | ВЫПОЛНЕНО, кроме живой чистой VM (ручной шаг) | `status/apply/rollback` в CLI; `apply` по умолчанию dry-run, `--confirm` - только явно; журнал `guard-journal.json` (`version`, `created_unix`, `deny_ids`, `entries[].previous`), `rollback` возвращает `Some(v)`/удаляет `None` в обратном порядке; тесты на `MemoryBackend` + отказ по allowlist до реестра; живой `status --json` и `apply --deny ...` (dry-run + отказ `VID_046D`) выполнены на хосте; `apply --confirm` на живой машине не выполнялся; на чистой VM не выполнялся (VM не предоставлена), сценарий - спека §10 | `a6e8c3b3` (`guard-registry-backend`), `083380eb` (`guard-cli`), `ca5d85e1` (`guard-review-fixes`); `0.1.0-guard-registry.md`, `0.1.0-guard-cli.md`, `0.1.0-guard-review-fixes.md`, `docs/specs/vendor-autoinstall-block.md` §10 |
| 3 | G710+: `gearport g710 status` читает game mode без ошибки 7/8 байт; `leds/backlight/game-mode/profile/remap` пишут с backup, verify, rollback; живой прогон только по подтверждению владельца; USBPcap-эталон приложен или честно отмечен как отсутствующий | ВЫПОЛНЕНО по коду/тестам; живой прогон 0.1.0 - нет (по подтверждению); USBPcap отсутствует (честно) | `decode_game_mode` принимает 7 и 8 байт (8-й обязан быть `0xff`), 7-байтный write-кадр, 8-байтный read-back живой клавиатуры декодируется -> `Verified`; `run_session` - pre-state, запись в порядке remap -> backlight -> leds -> game-mode, read-back на каждом шаге, откат перезаписью pre-state; CLI-гейт `--yes`, IPC-гейт `confirm: bool` до открытия устройства; правильная длина кадра записи (7 vs 8) - открыта до USBPcap; `.pcap`/эталона в репозитории нет, отмечено явно | `f8135bab` (`g710-game-mode-8b`), `13de4117` (`g710-write-verify`), `3e054e57` (сшивка тестов 7/8), `b571013b` (`g710-ipc-agent`, `PROTOCOL_VERSION` 48 -> 49); `0.1.0-g710-game-mode.md`, `0.1.0-g710-write.md`, `0.1.0-g710-ipc.md`, `docs/specs/g710-usbpcap-etalon.md` |
| 4 | C547: `receiver pair/unpair` по умолчанию dry-run, живой режим только с `--confirm`; при заблокированном `lghub_agent` - понятная ошибка и ненулевой код; тесты | ВЫПОЛНЕНО; живой pair/unpair не выполнялся | без `--dry-run`/`--confirm` - ошибка с упоминанием обоих флагов и ненулевой код; `--confirm` эксклюзивен с `--dry-run`; занятый ресивер (`PairingError::Register`/`Hid`) -> сообщение про `lghub_agent`/других держателей и `ExitCode::FAILURE`; `--json` `{action, paired, slot, error}`; 4 новых юнит-теста + обновлённый тест слотов | `f68ca20f` (`receiver-live-pair`); `0.1.0-receiver-pair.md` |
| 5 | UI: панель G710+, редактор кнопок/DPI/подсветки G502 X, экран макросов и профилей; скриншоты живого окна | ЧАСТИЧНО | G502 X: разблокировано назначение DPI-действий (гейт `dpi_gestures || pointer`), честный статус подсветки для измеренной мыши без RGB/backlight, i18n во всех 24 каталогах; UI-макросов нет - только модель `gearport-core::macros`; `NamedProfile` - только модель/API `Config`, в UI не подключён; панель G710+ в `gearport-desktop` отсутствует (есть только IPC `run_g710`, вызовов из desktop нет); скриншотов окна 0.1.0 в репозитории нет, есть только `ui-0.1-main.png`, `ui-0.1-inspector.png`, `ui-0.1-import.png` | `8a7151fe` (`g502-ui-settings`), `04372cf7` (`macros-core`), `c5b48f6b` (`profiles-named`); `0.1.0-g502-ui.md`, `0.1.0-macros.md`, `0.1.0-profiles.md` |
| 6 | Импорт: Options+ detect/plan; мастер импорта редактирует план перед apply; реальный конфиг - только с бэкапом и подтверждением | ВЫПОЛНЕНО с оговоркой | `options-plus detect/plan` (read-only, синтетические фикстуры, эталонного дампа реального Options+ нет); мастер импорта: `Exclude/Restore`, `Change target`, счётчики Mapped/Unmapped/Excluded, `Reset plan` - правки только в UI-модели, в `Apply` не уходят (поле в IPC-контракте не добавлено); `migrate live`: без `--confirm` отказ код 2, бэкап `.gearport/backups/<plan_sha>/<n>-<файл>.<метка>.bak`, атомарная запись `.tmp` + rename, sha256-верификация, журнал/manifest, откат; пересечение с реальными конфиг-каталогами отклоняется до записи (`SandboxError::Overlap`, код 2); `failed`-цели с бэкапом теперь восстанавливаются; метка бэкапа уникальна | `54101790` (`optionsplus-adapter`), `889979ed` (`import-wizard-edit`), `f5fe1629` (`migrate-live-apply`), `6edd8170` (`migrate-review-fixes`); `0.1.0-optionsplus.md`, `0.1.0-import-edit.md`, `0.1.0-migrate-live.md`, `0.1.0-migrate-review-fixes.md` |
| 7 | C310: set exposure/brightness/contrast/saturation/sharpness/gain/white-balance и mute/volume микрофона, тесты и живой прогон | ВЫПОЛНЕНО по коду/тестам; живой set не выполнялся | C310: `gearport camera set <control> <value>` через `gearport_camera::set_control`/`set_auto` (UVC Windows/macOS/Linux), все перечисленные контролы в `CameraControl::ALL` (существовало до 0.1.0, без изменений в 0.1.0); микрофон: `set_audio_endpoint_volume`/`set_audio_endpoint_mute` (Windows `IAudioEndpointVolume`), CLI `gearport mic list/volume/mute`, запись только с `--confirm`, выбор эндпоинта точный id -> подстрока -> первый, маскировка приватных полей; тесты: `gearport-camera` 85 (+1 ignored), новые `mic::tests` в `gearport-cli`; живые set-вызовы на железе в 0.1.0 не выполнялись | `b612141f` (`microphone-volume-set`); `0.1.0-mic-set.md`, `hw-c310-mic.md`, `hw-live-audio-verify.md` |
| 8 | Упаковка: `dist\` + MANIFEST + SHA-256; MSI если WiX есть, иначе честная запись; `docs/reports/0.1.0-release.md` | ВЫПОЛНЕНО | `dist\` из 4 бинарников (gearport, gearport-agent, gearport-desktop, gearport-overlay) + `MANIFEST.txt` (размер + SHA-256, без имени хоста и путей), zip `gearport-0.1.0.zip` + `.sha256` + `SHA256SUMS.txt`, распаковка и сверка хешей; MSI не собран: WiX/candle/light/dotnet SDK на ПК отсутствуют - зафиксировано; `Gearport.wxs` проверен статически; `packaging/winget/` - 2 манифеста схемы 1.6.0 с плейсхолдерами `InstallerSha256` (64 нуля) и `InstallerUrl`; `0.1.0-release.md` написан | `cb81b00b` (`msi-winget`), `914986eb` (`release-0.1.0`); `0.1.0-package.md`, `0.1.0-release.md` |

Итог по таблице: пункты 2, 3, 4, 6, 7, 8 - выполнены (с указанными
оговорками/ручными шагами), пункт 1 - частично (тесты: 2 таргета с
предсуществующими падениями, не связанными с кодом 0.1.0, см. §6), пункт 5 -
частично. Живые прогоны 0.1.0 (G710+ запись, C547 pair/unpair, C310 set,
mic set, guard apply --confirm, чистая VM) - не выполнялись и требуют
подтверждения владельца (§5).

## 2. Детали и факты

### 2.1 Гейты (DoD 1)

- `fmt`: было 52 дифф-блока в 16 файлах (exit 1), применён `cargo fmt --all`
  (20 файлов, +205/-147), после - `fmt --all -- --check` exit 0.
- `clippy --workspace --all-targets`: было 8 предупреждений, 0 ошибок; после
  правок (манифесты: `description` из `[workspace.package]`, перенос
  `gearport-permissions`/`gearport-inject`/`gearport-hook` в target-секции;
  код: `#[expect(too_many_lines)]` в `options_plus::plan`, объединение веток
  `g710::control_error`, `;` и let-chain в `import_wizard.rs`) - exit 0,
  0 предупреждений (`0.1.0-gates.md`, `ad084298`).
- Тесты по крейтам: повторный полный прогон на `de3e5218` (29.12.2026,
  `test --workspace --no-fail-fast`, детали и падения - §6) и последние
  числа из отчётов волн:

| Крейт | Прогон на `de3e5218` | В отчётах волн | Отчёт |
|---|---|---|---|
| `gearport-advice` | 17 passed | 16 | `wave34-review.md` |
| `gearport-guard` | 17 passed | 17 | `wave34-review.md` |
| `gearport-legacy` | 93 lib + 5 `decode_corrupt` + 3 `replay` (+2 живых `#[ignore]`) | 93+5+3 | `0.1.0-g710-write.md` |
| `gearport-migrate` | 122 passed | 122 | `0.1.0-migrate-review-fixes.md` |
| `gearport-qa` | 35 + 3 + 3 + 3 | 35+3+3+3 | `0.1.0-g710-game-mode.md` |
| `gearport-agent` | main 97, mock 40 | mock 40, main 91 (4 падения `tray_model` исправлены `93ba7527`) | `0.1.0-g710-ipc.md`, `wave34-review.md` |
| `gearport-agent-core` | 969 passed | 969 | `0.1.0-g710-ipc.md` |
| `gearport-assets` | 32 passed | - | - |
| `gearport-camera` | 85 passed, 1 ignored | 85 (+1 ignored) | `wave33-review.md` |
| `gearport-cli` | 411 passed | 411 | `wave34-review.md` |
| `gearport-core` | 562 passed | 561 | `wave33-review.md` |
| `gearport-desktop` | 976 passed | 976 | `wave34-review.md` |
| `gearport-device` | 907 passed | - | - |
| `gearport-device-registry` | 30 passed | - | - |
| `gearport-fixture` | 42 passed | - | - |
| `gearport-flow` | lib 61 (+1 ignored), `session_manager` 6, `quic_protocol` 19 (повторный прогон; в батче - «never executed, os error 2») | - | - |
| `gearport-hid` | 70 passed | - | - |
| `gearport-hidpp` | 414 passed | - | - |
| `gearport-hidpp-derive` | 10 passed | - | - |
| `gearport-hook` | 37 passed (+1 doc-test) | - | - |
| `gearport-inject` | 64 passed, 1 ignored | - | - |
| `gearport-ipc` | 11 lib + 41 `wire_format` = 52 | 52 | `0.1.0-g710-ipc.md` |
| `gearport-overlay` | 72 passed, **4 failed** | - | §6 |
| `gearport-permissions` | 0 tests | - | - |
| `gearport-ui` | 7 + `catalog_parity` 1 | - | `0.1.0-import-edit.md` |
| `xtask` | 200 passed, **3 failed** | - | §6 |

- Итого: 32 таргета с тестами `0 failed` (плюс 6 таргетов с 0 тестов);
  2 таргета с падениями (`gearport-overlay`, `xtask`), оба вне изменений
  0.1.0 - разбор в §6.
- Примечание: `0.1.0-gates.md` фиксирует гейт по крейтам (`agent-core`,
  `migrate`, `desktop`), полный `--workspace` прогон - §6.

### 2.2 Изменения по крейтам и зонам (коммиты 0.1.0)

| Коммит | Тема | Отчёт |
|---|---|---|
| `a6e8c3b3` | guard: Windows-бэкенд реестра (allowlist по `default_policy`, только HKLM, `MemoryBackend` в тестах) | `0.1.0-guard-registry.md` |
| `083380eb` | guard CLI: `status/apply/rollback`, dry-run по умолчанию, `--confirm`, журнал JSON | `0.1.0-guard-cli.md` |
| `f8135bab` | G710+ game mode: decode 8-байтного кадра | `0.1.0-g710-game-mode.md` |
| `13de4117` | G710+ control: `run_session` с pre-state, verify, откатом; 7/8-байтный `0x0305`; `MockChannel`-тесты | `0.1.0-g710-write.md` |
| `b571013b` | G710+ IPC + агент: `run_g710`, `G710Request/Response/Error`, `confirm: bool`, `PROTOCOL_VERSION` 49 | `0.1.0-g710-ipc.md` |
| `8a7151fe` | G502 X UI: DPI-действия при `pointer`, статус подсветки, i18n | `0.1.0-g502-ui.md` |
| `b9fc5d2e` | реестр 0.1.0 (`0.1.0-backlog.md`) + ревю wave31 | `0.1.0-backlog.md`, `wave31-review.md` |
| `04372cf7` | `gearport-core::macros`: `Macro`, `MacroStep`, `MacroLibrary`, валидация, лимиты | `0.1.0-macros.md` |
| `1e4e62c6` | `battery_health` (модель здоровья батареи) | `0.1.0-battery-health.md` |
| `54101790` | `options_plus`: detect/plan, read-only, приватность | `0.1.0-optionsplus.md` |
| `b612141f` | микрофон: `set_audio_endpoint_volume/mute` + CLI `mic` с `--confirm` | `0.1.0-mic-set.md` |
| `889979ed` | мастер импорта: редактирование плана (UI-модель) | `0.1.0-import-edit.md` |
| `c5b48f6b` | `NamedProfile`: именованные пер-апп профили в конфиге | `0.1.0-profiles.md` |
| `f5fe1629` | `migrate live`: живой путь с бэкапом/верификацией/откатом | `0.1.0-migrate-live.md` |
| `f68ca20f` | receiver pair/unpair: живой режим за `--confirm`, обработка занятого ресивера | `0.1.0-receiver-pair.md` |
| `3507fadc` | ревю wave32 | `wave32-review.md` |
| `ca5d85e1` | фиксы ревю wave32: `WindowsRegistryBackend` в CLI, валидация журнала, идемпотентный `remove`, докстринг `encode_game_mode` | `0.1.0-guard-review-fixes.md` |
| `214786e6` | CLI `battery health` (честный вердикт `Unknown`) | `0.1.0-battery-cli.md` |
| `8b0984c7` | крейт `gearport-advice` + `gearport help` | `0.1.0-advice-base.md` |
| `334ca3ab` | WP9: mio-патч (#2863), гард кольца (#2701), заметки #2777/#2642/#2911/#2837/#2915 | `0.1.0-wp9.md` |
| `cb81b00b` | winget-манифесты + `scripts/package-release-0.1.0.cmd` | `0.1.0-package.md` |
| `fdea0a6f` | ревю wave33 | `wave33-review.md` |
| `9aa3ceea` | контент советов `data/*.json` (10+) | `0.1.0-advice-content.md` |
| `914986eb` | `0.1.0-release.md`: release-сборка, dist, MANIFEST, zip | `0.1.0-release.md` |
| `a3913e5c` | ревю wave34 | `wave34-review.md` |
| `6edd8170` | фиксы ревю wave33 (`migrate live`: пересечение с реальными каталогами, откат `failed` с бэкапом, уникальная метка бэкапа, пометка про идемпотентность) | `0.1.0-migrate-review-fixes.md` |
| `ad084298` | fmt/clippy по workspace | `0.1.0-gates.md` |

Вне списка: `93ba7527` (`fix: tray tests expect Gearport brand strings`,
4 падения `tray_model::tests::controls`), `3e054e57` (сшивка тестов 7/8
после двух волн game-mode).

### 2.3 Артефакты release 0.1.0 (из `0.1.0-release.md`)

Сборка `b7c56543` (29.12.2026 09:03-09:17), `dist\`:

| Артефакт | Размер, байт | SHA-256 |
|---|---|---|
| `gearport.exe` | 14 145 536 | `FD15A0D504AD52FC5D4AC222462BE6124349953DADCEACC03D41D1F62EFAA942` |
| `gearport-agent.exe` | 24 947 712 | `FA7E1F5B55F09256356C6680861205CEC3C7C1AD12110C3C2AECD85273840AC6` |
| `gearport-desktop.exe` | 43 908 608 | `2160B3EC690B69A829FF0B3DB7C7380EBA61487CF6975D7C4198651DC9CD0D91` |
| `gearport-overlay.exe` | 14 203 904 | `C5551CF2C654BA727729B18472E5A460B205DD28860DE43FF1821274B2E27FD1` |
| `MANIFEST.txt` | 803 | `A9AE618D1152A3FA17E22E500E408212C278E2DBF7C0C54D6F54C8FBBD509A05` |
| `gearport-0.1.0.zip` | 35 003 516 | `7ED68A5FD80DBAF43863632E4AE1C6D74A6D8125DE9134B4C90B446BA5CEC606` |

Замечания: `dist\` в `.gitignore` (`/dist/`), артефакты не коммитятся;
версия в `Cargo.toml`/`CHANGELOG.md` - `0.1.0` (унаследована от форка),
марка релиза - 0.1.0 / `VERSION=0.1.0`; тег `0.1.0` не создавался; публикации
не было.

## 3. Матрица устройств

Живое железо на хосте (из `0.1.0-release.md` §3, `hw-matrix-status.md` §1):
приёмник C547, G502 X LS (в слоте, мышь в спячке), G710+ (`046d:c24d`),
C310 (`046d:081b`) + его микрофонный эндпоинт (`MI_02`).
Режимы: **live** - реальное обращение к устройству; **dry-run** - без
записи; **по подтверждению** - только с явным флагом/подтверждением
владельца.

| Устройство | Live (что реально прогнано) | Dry-run | По подтверждению | Открыто / статус | Отчёт |
|---|---|---|---|---|---|
| G502 X LS (`046d:409f` в C547) | детект `paired`/`mouse`, слот 1 в `devices --json`; `battery/firmware/features_count` = `null`/`0` (спячка) | чтения `diag`/`read_dpi`/`read_onboard bb` - только чтение | UI-настройки кнопок/DPI/подсветки сохраняются в конфиг + `ReloadConfig`/`set_dpi` по действию пользователя (не запускалось в 0.1.0) | чек-лист `g502x-live-checklist.md` §8 - 0/8 (мышь спит); скриншота 0.1.0 нет | `hw-g502-live-check.md`, `0.1.0-g502-ui.md`, `0.1.0-release.md` §3-4 |
| G710+ (`046d:c24d`) | `g710 status`/`backup` (read-only) - LED `0x02`, `backlight_report: 0`; запись LED `Verified` с возвратом в pre-state; подсветка через кэш хоста (`NotTrusted`); `g710` без `--yes` - отказ RC=1 (всё в 0.1, `hw-g710-write.md`, `hw-g710-live-proof.md`); `devices --json` из `dist\` видит клавиатуру | `status`/`backup` - только чтение; `game-mode`/`leds`/`backlight`/`profile`/`remap` без `--yes` отказывают до транспорта | запись - только `--yes` (CLI) / `confirm: true` (IPC); в 0.1.0 живой записи не было | game mode: 8-байтный кадр декодируется после `f8135bab`/`13de4117`, но живого повтора `g710 status` после фикса нет; фича 9 (remap) - read-back не совпал (`ff` в 7-й позиции), нужен USBPcap (сценарий E/F); `.pcap`-эталона нет | `hw-g710-write.md`, `hw-g710-live-proof.md`, `0.1.0-g710-game-mode.md`, `0.1.0-g710-write.md`, `0.1.0-g710-ipc.md` |
| C547 (`046d:c547`, Lightspeed) | `devices --json`: `transport: lightspeed`, слот 1 (G502 X LS) из инвентаря; `receiver slots --json`: RC=0, `count: 0`, stderr о неудачном чтении слотов | `pair/unpair --dry-run` - план без записи; без флагов - ошибка с подсказкой | `pair/unpair --confirm` (живой, через `gearport-device::pairing`); при занятом ресивере - сообщение про `lghub_agent` и `ExitCode::FAILURE` | живой `0xB5` (слоты, pair/unpair) не проходит, пока запущен `lghub_agent`; живой pair/unpair в 0.1.0 не выполнялся; остановить G HUB и повторить - ручной шаг | `hw-matrix-status.md` §2.2, §4; `0.1.0-receiver-pair.md`; `0.1.0-release.md` §4-5 |
| C310 (`046d:081b`, камера) | энумерация, 10 UVC-контролов (exposure, brightness, contrast, saturation, sharpness, gain, white balance, ...), `camera get` | чтение контролов - без записи | `camera set <control> <value>` (запись в регистры камеры; отдельного `--confirm`-гейта у существующей команды нет - поведение до 0.1.0) | живой `camera set` в 0.1.0 не выполнялся; set-путь покрыт тестами `gearport-camera` (85, +1 ignored) | `hw-c310-mic.md`, `hw-live-audio-verify.md`, `0.1.0-mic-set.md` |
| Микрофон C310 (`USB\VID_046D&PID_081B&MI_02`) | 13 capture-эндпоинтов, C310 `active`, `is_default: true`, `volume_pct: 76`, `device_path` непустой | `mic list` - только чтение | `mic volume <0..=100> --confirm`, `mic mute <on|off> --confirm` (Windows `IAudioEndpointVolume`); `--uid` - точный id/подстрока/первый; приватность - `SerialPolicy` как у `devices` | живой set в 0.1.0 не выполнялся (`0.1.0-mic-set.md`: следующий шаг) | `hw-c310-mic.md`, `hw-live-audio-verify.md`, `0.1.0-mic-set.md` |

## 4. Открытые находки

### 4.1 `wave33-review.md` (ревю волны 33)

| ID | Суть | Статус на `de3e5218` |
|---|---|---|
| HIGH-1 | `migrate live` не отклоняет пересечение с реальными конфиг-каталогами (G HUB/LGS, `.config/gearport`), хотя справка это обещает | ЗАКРЫТО `6edd8170`: `apply_live` -> `ensure_sandbox`, `SandboxError::Overlap` (код 2) до записи, тест `live_rejects_real_config_dir_before_writes`; `0.1.0-migrate-review-fixes.md` |
| HIGH-2 | откат пропускает цели со статусом `failed`, хотя бэкап уже сделан | ЗАКРЫТО `6edd8170`: фильтр `status != "failed" \|\| backup.is_some()`, `backup`/`was_absent` пишутся и в `failed`-запись, тест `rollback_restores_failed_entries_with_backup_only` |
| MEDIUM-1 | метка бэкапа - секунды, повторный `live` в ту же секунду затирает бэкап | ЗАКРЫТО `6edd8170`: `unique_backup_path` с суффиксом `-2`, `-3`, тест `live_backup_name_collisions_get_counter_suffix` |
| MEDIUM-2 | идемпотентный `live` не перепроверяет содержимое на диске | ЗАКРЫТО документально (`6edd8170`): пометки в `live.rs`, доке `apply_live`, справке `Live`; поведение сохранено (для сверки - `verify`) |
| LOW-1 | битый символ (мусорные CJK-знаки) в доке `live.rs:7`, дубль докстринга `epoch_to_iso8601` | ЗАКРЫТО `6edd8170` |
| LOW-2 | `macros.rs`: лимит текста `s.len()` в байтах при формулировке «символов»; `total_delay_ms()` - `sum()` без `saturating_*` | ОТКРЫТО: `macros.rs:172` по-прежнему `s.len() > MAX_TEXT_PATH_LENGTH`, `total_delay_ms` (строки 186-194) - обычный `sum()`. Для валидированного `Macro` сумма <= 600 000, дефект только для структуры, собранной в обход `Macro::new`; LOW |
| LOW-3 | `deserialize_profiles`/`app_profiles` допускают имя, которого нет в `[profiles]`; валидация - на чтении | ОТКРЫТО (поведение не менялось): `app_profiles` в `config/device.rs` без проверки ссылки при десериализации, рантайм-фильтр гасит. LOW |
| LOW-4 | `options_plus::count_profile_files` - `unwrap_or(0)` при невозможном `u32` | ОТКРЫТО (косметика). LOW |
| LOW-5 | `mic::set` - `pick_endpoint` по подстроке может выбрать не тот порт при пересечении подстрок | ОТКРЫТО, документировано: точный id имеет приоритет (`mic.rs`), риск снижен. LOW |

### 4.2 `wave34-review.md` (ревю волны 34)

| ID | Суть | Статус на `de3e5218` |
|---|---|---|
| Critical/High | нет | - |
| M1 | `JournalFile::load` не сверяет `version` с `JOURNAL_VERSION` | ОТКРЫТО: `crates/gearport-cli/src/cmd/guard.rs:390-418` - `validate()` проверяет только пары `(key, name)` против `build_policy(&deny_ids)`, поле `version` не проверяется |
| M2 | winget-манифест не готов к подаче: `InstallerSha256` = 64 нуля, `InstallerUrl` на `v0.1.0`, `Silent` = `/passive` | ОТКРЫТО (документированное состояние): `packaging/winget/EightPaws.Gearport.yaml:32-36` содержит плейсхолдеры; `0.1.0-package.md` §3, `0.1.0-release.md` §4.2 - заполнить при первой публичной выгрузке |
| L1 | `render()` печатает `target=1` как «целевое: 1» без имени файла | косметика, не менялось |
| L2-L4 | `blocked_ids` регистронезависим; `gearport help` exit 1 на подсказке; имена `gearport-*` vs `EightPaws.Gearport` - разные оси | корректно / к сведению |

### 4.3 Прочие открытые пункты (из отчётов 0.1.0 и прогона §6)

- **Падения тестов на `de3e5218` (новое, из прогона §6):**
  - `gearport-overlay` (bin): 4 теста (`tests::overlay_window_titles_keep_brand_and_translate_in_every_locale`,
    `ring::tests::reusable_ring_window_resets_hover_hands_off_session_and_retitles`,
    `tests::all_four_overlay_windows_are_named_in_the_active_language`,
    `tests::multi_display_ring_opening_names_every_window`) - код строит
    заголовки `Gearport ...`, тесты ждут `Gearport ...`. Локали переименованы
    в wave2 (`b93d9976`, `Gearport Actions Ring`), тесты не обновлены;
    `gearport-overlay/src/{tests,ring}.rs` в 0.1.0 не менялись (в `ad084298`
    только `Cargo.toml`). Падение предсуществующее, но DoD 1 («тесты всех
    крейтов 0 failed») не выполняется.
  - `xtask` (bin): 2 теста `commands::release::checkout_version_bump::tests::*`
    падают из-за окружения - глобальный `core.hooksPath = D:/Programs/hermes/scripts/git-hooks`
    запрещает прямой коммит в `main` в temp-репозитории теста (в чистом
    окружении зелёные); 1 тест
    `commands::macos::bundle::identity::tests::a_dev_bundle_fails_production_verification`
    - текст ошибки (`app: CFBundleIdentifier is Some("org.gearport.gearport-dev"), expected ...`)
    не совпадает с ожиданием теста; `xtask/src` в 0.1.0 не менялся.
  - `gearport-flow --test quic_protocol`: в батче - «could not execute process
    ... (never executed), os error 2»; повторный отдельный прогон - 19/19
    passed. Транзиентный сбой запуска, не дефект кода.
- `gearport-agent`: 4 падения `tray_model::tests::controls` на момент волны 32
  (бренд-строки) исправлены `93ba7527`; на `de3e5218` main-таргет 97/97.
- Импорт: правки мастера (`Exclude`/`Change target`) не уходят в `Apply` -
  нужен append-only контракт `MigrateRequest::Apply` (`0.1.0-import-edit.md`
  «Ограничения»).
- Options+: адаптер проверен на синтетических фикстурах, эталонного дампа
  реального хоста Options+ нет (`0.1.0-optionsplus.md`).
- G710+: длина кадра записи `0x0305` (7 или 8 байт) и read-back фичи 9 -
  до USBPcap-захвата (сценарии E/F); `.pcap` в репозитории отсутствует.
- MSI не собран (WiX нет), winget-манифесты с плейсхолдерами.
- `0.1.0-release.md` §4: G502 X LS в спячке - `battery`/`firmware` = `null`;
  `reconfigure 0.1.0` не менялся; артефакты только Windows x64.
- Спеки `docs/specs/g710-*.md`, `GEARPORT-CODE-MAP.md` и Python-инструменты
  (`tools/usbpcap_g710_parse.py` и др.) сохраняют 7-байтную формулировку
  кадра - отмечено в `0.1.0-g710-game-mode.md` как замечание мейнтейнеру.

## 5. Ручные шаги (требуют подтверждения владельца)

1. G710+ (живое железо): `gearport g710 status` после фикса 8-байтного
   декодера (ожидается `game mode: on/off` вместо `not read`); запись
   `leds/backlight/game-mode/profile/remap` - только с `--yes` и только по
   подтверждению; вернуть pre-state через `gearport g710 backup`.
2. USBPcap-эталон G710+: установить USBPcap, снять сцены по
   `docs/specs/g710-usbpcap-etalon.md` (S0-S5, сценарии E/F), приложить
   `.pcap` или зафиксировать отсутствие; разбор - `tools/usbpcap_g710_parse.py`.
3. C547: остановить `lghub_agent` (G HUB), проверить `gearport receiver slots
   --json`, затем живой `gearport receiver pair/unpair --confirm` (по
   подтверждению).
4. §12 guard: чистая Windows VM (снапшот) по `docs/specs/vendor-autoinstall-block.md`
   §10: `gearport guard status --json` до/после, `apply --confirm` (нужны
   права администратора), `reg export`, `pnputil`, перезагрузка,
   `gearport guard rollback --confirm`; на текущем хосте `apply --confirm`
   не выполнялся.
5. C310/микрофон: живой прогон `gearport camera set exposure|brightness|contrast|saturation|sharpness|gain|white_balance <v>` и `gearport mic volume|mute --confirm` (с возвратом исходных значений).
6. G502 X LS: разбудить мышь, пройти `docs/specs/g502x-live-checklist.md` §8.
7. Упаковка: установить .NET SDK + WiX 6.0.1.0, собрать MSI по `0.1-msi.md` /
   `0.1.0-package.md`; выложить артефакты и заменить плейсхолдеры
   `InstallerSha256`/`InstallerUrl` в `packaging/winget/`; сабмит в
   `microsoft/winget-pkgs` - вручную.
8. UI (если требуется для приёмки п.5): скриншоты живого окна 0.1.0
   (G502 X настройки, мастер импорта) и панель G710+ - в 0.1.0 не делались.

## 6. Чем проверено (повторный прогон на `de3e5218`)

Команда (worktree `D:\work\gearport-wt\w7`, 29.12.2026):
`D:\work\gearport\cargo-msvc.cmd test --workspace --no-fail-fast`,
лог `w7-tests.log` (полный вывод - вне репозитория; 22 doc-test-прогона,
`0 failed`, в `gearport_hook` 1 passed).

Итог: 40 целей с результатом `test result` - 32 с тестами `0 failed`, 6 с 0 тестов, 2 с
падениями (плюс `quic_protocol`, см. ниже):

1. `gearport-overlay --bin gearport-overlay`: 72 passed, 4 failed
   (`overlay_window_titles_keep_brand_and_translate_in_every_locale`,
   `reusable_ring_window_resets_hover_hands_off_session_and_retitles`,
   `all_four_overlay_windows_are_named_in_the_active_language`,
   `multi_display_ring_opening_names_every_window`). Причина: код берёт
   заголовки из локалей (`Gearport Actions Ring` с wave2 `b93d9976`), тесты
   сравнивают с `Gearport ...`. Крейт в 0.1.0 не менялся (в `ad084298` -
   только `Cargo.toml`). Повторный отдельный прогон - те же 4 падения.
2. `xtask --bin xtask`: 200 passed, 3 failed.
   - `checkout_version_bump::tests::{manifest_history_finds_a_nonstandard_version_bump,
     release_commit_subject_wins_over_manifest_history}` - в temp-репо
     `git commit` отклонён глобальным хуком
     (`core.hooksPath = D:/Programs/hermes/scripts/git-hooks`: «прямой коммит
     в main запрещён»); окружение хоста, не код.
   - `macos::bundle::identity::tests::a_dev_bundle_fails_production_verification`
     - тест требует, чтобы ошибка называла dev-идентичность и канал; вывод
       `app: CFBundleIdentifier is Some("org.gearport.gearport-dev"), expected
       "org.gearport.gearport" on the production channel` не проходит проверку
       теста. Воспроизводится одиночным прогоном; `xtask/src` в 0.1.0 не менялся.

Транзиент: `gearport-flow --test quic_protocol` в общем батче упал без запуска
(`could not execute process ... (never executed), os error 2`); отдельный
повтор `test -p gearport-flow --test quic_protocol` - 19 passed, 0 failed.

Повторные проверки на `de3e5218` (29.12.2026, `D:\work\gearport\cargo-msvc.cmd`):

- `cargo fmt --all -- --check` - **exit 1**, 14 дифф-блоков:
  `gearport-advice/src/lib.rs` (3), `gearport-migrate/src/live.rs` (10),
  `gearport-migrate/src/rollback_manifest.rs` (1). Причина: в `ad084298`
  формат был применён ко всей workspace, но мерж `063730a7`
  (`git diff ad084298..063730a7`) вернул эти файлы к
  непроформатированному состоянию (ветки w3/w5/w6 вклинились в историю
  после `gates-fmt-clippy`). Формат-гейт требует повтора `cargo fmt --all`
  и повторного гейта - это не проблема тестов, а разрыв порядка мержей.
- `cargo clippy --workspace --all-targets -- -D warnings` - **exit 0**,
  0 предупреждений (включая `gearport-advice`/`gearport-migrate` -
  изменения формата на clippy не влияют).
- `gearport-flow --test quic_protocol`: в этом прогоне снова
  «could not execute ... (never executed)» (артефакт сборки в
  `target/debug/build`, не код); повторный отдельный прогон ранее - 19/19
  (см. выше).

Повторный прогон не заменяет живые проверки из §5 и не отменяет открытые
находки §4.
