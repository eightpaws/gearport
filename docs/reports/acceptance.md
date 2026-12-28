# Acceptance-map: критерии готовности против факта

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w6`, ветка `wave21/w6`,
HEAD `f05adf59` (merge wave20: wave20/w9) - точка после волны 20.
База критериев: `plan-72h.md` (v3) раздел "Критерии готовности 40-часового
окна", строки 121-129 (доступен по пути
`C:\Users\Greensneak\Documents\Gearport\plan-72h.md`).
Все прогоны в этом документе - свежие, 28.12.2026, на HEAD `f05adf59`,
только через `D:\work\gearport\cargo-msvc.cmd`. Код не менялся.
Подробности прогонов - в `docs/reports/72h-J-w6.md`.
Предыдущая редакция: волна 19 (`f32c757f`, на базе `bacb76d7`).

## 1. Таблица: критерий против факта

| # | Критерий (plan-72h.md §Критерии) | Файл / команда | Результат (факт) | Статус |
|---|---|---|---|---|
| 1 | `check --workspace` имеет зафиксированный результат; `test -p openlogi-core` зелёный | `cargo-msvc.cmd check --workspace`; `cargo-msvc.cmd test -p openlogi-core` | check EXIT 0 (10 предупреждений: манифест-сводки, `unused field description` в `workspace.package`; 0 ошибок кода); test EXIT 0, 529 passed, 0 failed (свежий прогон 28.12.2026, `72h-J-w6.md` §2) | ЗАКРЫТО |
| 2 | WP0 (минимальное переименование), WP0.1 (карта v2), WP1 (replay, feature flags, фазц, прототип differential runner) закрыты | `crates/openlogi-cli/Cargo.toml` (`[[bin]] name = "gearport"`); `docs/GEARPORT-CODE-MAP.md`; `cargo-msvc.cmd test -p gearport-qa` | Бинарь `target/debug/gearport.exe` пересобран и запускается (живой `devices --json`, §7); карта кода на месте; QA: 40 passed, 0 failed (свежий прогон) | ЗАКРЫТО (с оговорками: `.wxs` пакует `openlogi.exe`; хардкод пути `D:\work\gearport\cargo-msvc.cmd` в `scripts/demo-dry-run.cmd`, `e2e-migrate.cmd`, `build-release.cmd` - приёмка MSI вынесена за 72 ч) |
| 3 | WP2: `gearport devices --json` работает на этом ПК, read-only | `./target/debug/gearport.exe devices --json` | EXIT 0, живой прогон 28.12.2026: 3 устройства - Lightspeed Receiver 046d:c547, G502 X LS (paired), Logi C310; все `serial: null`, на уровне документа `private_suppressed: true`, `source: "direct"` (лог в `72h-J-w6.md` §3) | ЗАКРЫТО (read-only) |
| 4 | WP4: PR #2230 перебазирован, тесты на фикстуре зелёные; живая проверка G502 X - по чек-листу | `72h-B-w4.md` (PR #2230 перенесён как `dbc4c77b`); `cargo-msvc.cmd test -p openlogi-cli`; `docs/specs/g502x-live-checklist.md` | `openlogi-cli` 311 passed, 0 failed (свежий прогон; волна 20 добавила `cli-diag-legacy`, `c0de5825`); чек-лист `g502x-live-checklist.md` §8 - 0 из 8 чекбоксов закрыты (пересчитано 28.12.2026) | ЧАСТИЧНО: ребейз+тесты да; живая проверка - ручная (см. §4) |
| 5 | WP5: фикстура g710-001 и скелет `gearport-legacy` с чтением; запись - только если успеем и безопасно | `fixtures/devices/g710-001`; `cargo-msvc.cmd test -p gearport-legacy` | Фикстуры на месте; `gearport-legacy`: 71 (68 lib + 3 replay) passed, 0 failed; `writer.rs` - только симуляция; запись на живое устройство по-прежнему запрещена (нет байт-в-байт эталона, USBPcap не установлен) | ЗАКРЫТО (чтение/симуляция; запись - осознанно не закрыта) |
| 6 | WP7: detect, бэкап, план на реальных G HUB и LGS; секретов в отчётах нет; в конфиг не пишет | `./target/debug/gearport.exe migrate detect --json`; `docs/reports/security-audit.md`; `docs/reports/72h-final-demo.md`; `docs/reports/e2e-migrate.log` | detect: живой прогон 28.12.2026, EXIT 0: G HUB present (`settings.db` 90112 байт, sha `9f9741c9...7c5c6`), LGS 9.04.49, `registry_key_present: true`, `secret_values_ignored: 0`, `conflict_ghub_lgs: true`; `gearport-migrate`: 102/102; e2e-цикл RC=0 (`e2e-migrate.log`, `72h-H-w4.md`) но только на демо-плане - см. известные HIGH | ЗАКРЫТО (с оговорками: настоящий LGS-план неприменим, e2e прошёл по демо-плану) |
| 7 | Нет открытых critical после ревью; отчёты 72h-A..J и итог в `docs/reports/` | `cargo-msvc.cmd fmt --all -- --check`; `cargo-msvc.cmd clippy -p gearport-migrate -p openlogi-cli -p openlogi-device --all-targets -- -D warnings` | `fmt --check` - EXIT 1: 112 блоков «Diff in» (раскладка в §3); `clippy` - EXIT 101: 11 ошибок (lib) + 17 (lib test), все в `gearport-migrate`, `openlogi-cli`/`openlogi-device` своих ошибок не дают; `72h-G*` и `72h-I*` не заведены | ЧАСТИЧНО: гейты fmt/clippy красные на текущем HEAD, отчёты G/I отсутствуют |

## 2. Что закрыто (свежий прогон 28.12.2026, HEAD `f05adf59`)

- Критерий 1: `check --workspace` - EXIT 0, 0 ошибок кода, 10
  предупреждений (все манифестные); `test -p openlogi-core` - 529/529.
- Критерий 2: WP0 (`gearport`-бинарь пересобран, `devices` живьём),
  WP1 (40 тестов QA: реплей фикстур, манифесты, фазц, differential
  runner) - всё зелёное.
- Критерий 3: `devices --json` живьём - 3 устройства, сериалы
  подавлены (`private_suppressed: true`), `source: "direct"`
  (агента на ПК нет).
- Критерий 4 (часть): `openlogi-cli` 311/311 (волна 20: +12 тестов
  `cli-diag-legacy`, `c0de5825`), фикстура `g502-x-lightspeed-001`
  загружается (тесты QA зелёные).
- Критерий 5: фикстура `g710-001` + `gearport-legacy` 71/71
  (68+3), чтение и симулированная запись с откатом.
- Критерий 6: `migrate detect` живьём на реальном G HUB + LGS
  (9.04.49), 0 секретов в выводе; e2e-цикл волны 19
  (`e2e-migrate.log`, RC=0) - но только на демо-плане.
- Новый в волне 20: крейт `gearport-guard` (52f40634) - 10
  тестов, 0 failed.

Сводка свежих прогонов (все - 0 failed):
`openlogi-core` 529, `gearport-qa` 40, `gearport-migrate` 102,
`gearport-legacy` 71, `openlogi-cli` 311, `openlogi-camera` 81,
`openlogi-device` 891, `gearport-guard` 10. Итого 2035 тестов.
Числа волны 19 (`acceptance.md` `f32c757f`) устарели: `openlogi-cli`
299 -> 311, `openlogi-camera` 80 -> 81, `gearport-guard` не учитывался.

## 3. Гейты - красные на текущем HEAD (факт)

- `cargo fmt --all -- --check` - EXIT 1: 112 блоков «Diff in»
  (волна 19 фиксировала 98 - число устарело). Раскладка
  (факт, `72h-J-w6.md` §4):
  `gearport-migrate` 68 (`sandbox.rs` 30, `lgs_plan.rs` 17, `wal.rs` 7,
  `sqlite_ro.rs` 6, `rollback_manifest.rs` 3, `convert.rs` 3,
  `plan.rs` 2), `gearport-guard` 13 (новый крейт волны 20),
  `openlogi-cli` 11 (`receiver.rs`), `gearport-legacy` 9,
  `gearport-qa` 7 (`fixture_manifests.rs`), `openlogi-desktop` 2,
  `openlogi-camera` 1 (`inventory.rs:658`), `openlogi-core` 1.
- `cargo clippy -p gearport-migrate -p openlogi-cli -p openlogi-device
  --all-targets -- -D warnings` - EXIT 101: 11 ошибок (lib) + 17
  (lib test), все в `gearport-migrate` (`convert.rs`, `plan.rs`,
  `sqlite_ro.rs`); набор тот же с волны 16. `openlogi-cli` и
  `openlogi-device` своих ошибок не дают. Борг пред-существующий
  (с волн 11), не закрыт ни одной волной.

## 4. Известные HIGH (открыты, код не менялся)

1. GUI stack overflow: прямой запуск `openlogi-desktop.exe` из консоли
   - stack overflow в main (находка `72h-H-w1.md`, волна 18);
   диагностика не выполнена, штатный путь -
   `cargo run -p openlogi-desktop`.
2. `lgs_plan` неприменим на этой машине: 6 апплетов LGS `settings.json`
   дают 6 идентичных целей `profile.json#game-applets`, `apply`
   правомерно отклоняет (код 2); причина - построитель
   `gearport-migrate/src/lgs_plan.rs` (`72h-H-w4.md` находка 1).
3. e2e прошёл только на демо-плане: полный цикл
   `apply -> verify -> rollback` на живом LGS невозможен до правки
   `lgs_plan`; сейчас конвейер доказан на детерминированном
   демо-плане (3 записи, `e2e-migrate.log`, `72h-H-w4.md`).
4. Красные гейты `fmt` (112 блоков) и `clippy` (28 ошибок
   `gearport-migrate`) - помечены как HIGH-операционные в
   `wave17-review.md`, долг с волн 11-16.

## 5. Что осталось (проверено на дереве 28.12.2026)

- `packaging/windows/OpenLogi.wxs:166` - по-прежнему `openlogi.exe`;
  `gearport.exe` в MSI не попадает (вынесено за 72 ч, план-ревью L5).
- Хардкод пути `D:\work\gearport\cargo-msvc.cmd` в
  `scripts/demo-dry-run.cmd`, `scripts/e2e-migrate.cmd`,
  `scripts/build-release.cmd`.
- G710 на этом ПК не подключён: живое чтение и запись не
  проверялись; USBPcap не установлен (фолбэк волны 9).
- Живая проверка G502 X по `g502x-live-checklist.md` §8: 0 из 8
  чекбоксов закрыты (пересчитано 28.12.2026); G502 X LS подключён
  (paired 409f) - проверка возможна, ручная.
- Запись на живое G710 по-прежнему запрещена: `encode_*` не сверен
  байт-в-байт против LGS.
- `list` печатает серийник приёмника открытым текстом (находка
  `72h-H-w8`): расходится с `devices --json`.
- `verify`/`rollback` отсутствуют в CLI-поверхности; e2e ходит через
  контрактный двойник `tools/sandbox_apply.py` (`72h-H-w4.md`
  находка 3).
- Medium, открытые: сбойный `rollback` пишется как
  `STATUS_ROLLED_BACK` (`wave16-review`); `CONVERT_SCHEMA_VERSION`
  зеркалит `SCHEMA_VERSION` (`wave12-review`); `slot_device_id`
  - хрупкость (`wave13-review`); `discover_receivers` прерывает обзор
  на первой ошибке `open_hidpp` (`wave17-review`).
- Отчёты `72h-G*` и `72h-I*` не заведены (блоки G/I окна не
  выполнялись как отдельные отчёты; часть поглощена `72h-итог.md`).

## 6. Ручные проверки, которые нужны

1. G502 X по `g502x-live-checklist.md` §8 (живой, подключён):
   `diag mouse-buttons` (ожидать `slots: 11`), `diag features`
   (сверить с кассетой `g502-x-lightspeed-001`), `diag dpi`
   (round-trip), `diag battery`, G-Shift (G8 при зажатом G7), останов
   спая с откатом.
2. G710: подключить устройство, установить USBPcap, снять лог
   M1-M3/G1-G6/подсветка/игровой режим, прогнать
   `tools/usbpcap_g710_parse.py --fixture`, затем живое чтение через
   `gearport-legacy` (запись - только после байт-в-байт эталона).
3. MSI-пакет: заменить `openlogi.exe` на `gearport.exe` в
   `OpenLogi.wxs`, пересобрать, проверить `gearport.exe` внутри.
4. Сценарий `--sandbox`: поведение `apply -> verify -> rollback` на
   копии `settings.db`; находка `wave16-review`: сбойный откат
   пишется как `STATUS_ROLLED_BACK` - проверить, что не воспроизводится.
5. Диагностика direct-запуска `openlogi-desktop.exe` (stack overflow,
   `72h-H-w1`).
6. Правка `lgs_plan`: разделение дублирующихся целей
   `profile.json#game-applets` (HIGH 2 выше).

## 7. Вердикт

Критерии 1, 2, 3, 5, 6 - закрыты (свежие прогоны на `f05adf59`,
раздел 2; с оговорками по MSI и демо-плану). Критерий 4 - частично:
кодовая часть зелёная (311/311), живая проверка G502 X не выполнена
(ручная). Критерий 7 - частично: 0 критических находок в ревью, но
гейты `fmt` (112 блоков) и `clippy` (28 ошибок `gearport-migrate`)
красные на текущем HEAD, отчёты G/I не заведены, 4 открытых HIGH
(раздел 4).

## 8. Откат

`git revert` коммита `wave21: acceptance-honest` (затрагивает этот
файл, `72h-итог.md` и `72h-J-w6.md`).