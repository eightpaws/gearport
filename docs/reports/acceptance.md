# Acceptance-map: критерии готовности 40-часового окна против факта

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w6`, ветка `wave19/w6`,
HEAD `bacb76d7` (merge wave18: wave18/w8) - точка после волны 18.
База критериев: `plan-72h.md` (v3) раздел "Критерии готовности 40-часового
окна", строки 121-129 (доступен по пути
`C:\Users\Greensneak\Documents\Gearport\plan-72h.md`).
Все прогоны в этом документе - свежие, 28.12.2026, на HEAD `bacb76d7`,
только через `D:\work\gearport\cargo-msvc.cmd`. Код не менялся.
Предыдущая редакция: волна 17 (HEAD `179ea8c0`).

## 1. Таблица: критерий против факта

| # | Критерий (plan-72h.md §Критерии) | Файл / команда | Результат (факт) | Статус |
|---|---|---|---|---|
| 1 | `check --workspace` имеет зафиксированный результат; `test -p openlogi-core` зелёный | `cargo-msvc.cmd check --workspace`; `cargo-msvc.cmd test -p openlogi-core` | check EXIT 0 (6.87 с, 10 предупреждений: 5 манифест-сводки, 4 unused-dependency, 1 `unused field description`; 0 ошибок кода); test EXIT 0, 529 passed, 0 failed | ЗАКРЫТО |
| 2 | WP0 (минимальное переименование), WP0.1 (карта v2), WP1 (replay, feature flags, фазц, прототип differential runner) закрыты | `crates/openlogi-core/src/brand.rs` (APP_ID `org.gearport.gearport`, APP_NAME `Gearport`); `crates/openlogi-cli/Cargo.toml` (`[[bin]] name = "gearport"`); `docs/GEARPORT-CODE-MAP.md` (v6, волна 17); `cargo-msvc.cmd test -p gearport-qa` | Бинарь `gearport` на месте и запускается (`target/debug/gearport.exe`); карта v6 на месте; QA: 35 (lib) + 3 (манифесты фикстур) + 2 (реплей G710) = 40 passed, 0 failed; фазц-цель `crates/gearport-qa/src/fuzz.rs`; `crates/gearport-qa/src/differential.rs` + `tools/differential_runner.py` на месте | ЗАКРЫТО (с оговорками: `.wxs` пакует `openlogi.exe`, `scripts/demo-dry-run.cmd` с хардкод-путём - отдельная приёмка MSI вынесена за 72 ч) |
| 3 | WP2: `gearport devices --json` работает на этом ПК, read-only | `./target/debug/gearport.exe devices --json` | EXIT 0; устройства: Lightspeed Receiver 046d:c547, G502 X LS (paired 409f), Logi C310 (камера); все `serial: null`, `private_suppressed: true`, `source: "direct"`; живой прогон 28.12.2026 | ЗАКРЫТО (read-only) |
| 4 | WP4: PR #2230 перебазирован, тесты на фикстуре зелёные; живая проверка G502 X - по чек-листу | `72h-B-w4.md` (PR #2230 перенесён как `dbc4c77b`); `crates/openlogi-core/src/binding/gaming.rs` (11 слотов); `cargo-msvc.cmd test -p openlogi-cli`; `docs/specs/g502x-live-checklist.md` | Ребейз и тесты зелёные: `openlogi-cli` 299 passed (волна 18: +10 тестов `receiver pair|unpair --dry-run`), фикстура `g502-x-lightspeed-001` загружается; чек-лист `g502x-live-checklist.md` §8 - 8 чекбоксов пустых, 0 закрытых (перепроверено 28.12.2026) | ЧАСТИЧНО: ребейз+тесты да; живая проверка - ручная (см. §4) |
| 5 | WP5: фикстура g710-001 и скелет `gearport-legacy` с чтением; запись - только если успеем и безопасно | `fixtures/devices/g710-001`, `fixtures/raw-hid/g710-001`; `cargo-msvc.cmd test -p gearport-legacy` | Фикстуры на месте; `gearport-legacy`: 68 (lib) + 3 (replay) = 71 passed, 0 failed; `writer.rs` - только симуляция (WritePlan/SimulatedDevice); запись на живое устройство по-прежнему запрещена (нет байт-в-байт эталона, USBPcap не установлен) | ЗАКРЫТО (чтение/симуляция; запись - осознанно не закрыта) |
| 6 | WP7: detect, бэкап, план на реальных G HUB и LGS; секретов в отчётах нет; в конфиг не пишет | `./target/debug/gearport.exe migrate detect --json`; `crates/gearport-migrate/src/backup.rs`, `sandbox.rs`; `docs/reports/security-audit.md`; `docs/reports/72h-final-demo.md` | detect: живой прогон 28.12.2026, EXIT 0: G HUB present (`settings.db` 90112 байт), LGS 9.04.49, `registry_key_present: true`, `secret_values_ignored: 0`, `conflict_ghub_lgs: true`; `gearport-migrate`: 102/102; песочница MEDIUM-находка закрыта `701da8b5` (волна 15); `demo-dry-run.log` (волна 18, 6 демо-команд, все коды 0), `72h-final-demo.md` на месте | ЗАКРЫТО (proven через `72h-final-demo.md`; сценарий `--sandbox` - ручной шаг §4) |
| 7 | Нет открытых critical после ревью; отчёты 72h-A..J и итог в `docs/reports/` | `docs/reports/wave17-review.md` (0 critical/ leaks в коде волны 17); `cargo-msvc.cmd fmt --all -- --check`; `cargo-msvc.cmd clippy -p gearport-migrate -p openlogi-cli -p openlogi-device --all-targets -- -D warnings` | Ревью волн 15-17: 0 критических находок; но `fmt --check` - EXIT 1: 98 блоков (93 в волне 17, +5 из `receiver.rs` волны 18); `clippy` - EXIT 101: те же 11 (lib) + 17 (lib test) ошибок в `gearport-migrate` (`plan.rs`, `sqlite_ro.rs`, `convert.rs`), `openlogi-cli`/`openlogi-device` своих ошибок не дают; `72h-G*` и `72h-I*` по-прежнему не заведены | ЧАСТИЧНО: критериев в отчётах нет, но гейты fmt/clippy красные на текущем HEAD и отчёты G/I отсутствуют |

## 2. Что закрыто

- Критерий 1: свежий `check --workspace` (EXIT 0, 0 ошибок кода) и
  `test -p openlogi-core` (529/529) на текущем HEAD, 28.12.2026.
- Критерий 2: WP0 (бинарь `gearport` запускается), WP0.1 (карта кода
  v6, волна 17), WP1 (40 тестов QA: реплей фикстур, манифесты, фазц,
  прототип differential runner) - свежий прогон, всё зелёное.
- Критерий 3: `gearport devices --json` живьём на этом ПК - свежий
  прогон 28.12.2026: 3 устройства, все сериалы подавлены,
  `private_suppressed: true`, источник `direct` (агента на ПК нет).
- Критерий 4 (часть): PR #2230 перебазирован, `openlogi-cli` 299/299
  (волна 18 добавила `receiver pair|unpair --dry-run`, +10 тестов),
  фикстура `g502-x-lightspeed-001` проходит.
- Критерий 5: фикстура `g710-001` + `gearport-legacy` 71/71 (68+3),
  чтение и симулированная запись с откатом.
- Критерий 6: `migrate detect` живьём на реальном G HUB + LGS
  (9.04.49), 0 секретов в выводе; `migrate plan --source ghub|lgs`
  и `convert` в CLI; песочница с SHA-256 (`backup.rs`) и манифестом
  отката (`rollback_manifest.rs`); демо-прогон волны 18
  (`72h-final-demo.md`) - 6 read-only команд, все коды 0.

Свежие прогоны этого окна на `bacb76d7` (все - 0 failed):
`openlogi-core` 529, `gearport-qa` 40 (35+3+2), `gearport-migrate` 102,
`gearport-legacy` 71 (68+3), `openlogi-cli` 299, `openlogi-camera` 80,
`openlogi-device` 891. Итого 2012 тестов.
Сборка GUI: `build -p openlogi-desktop` - EXIT 0 (1 м 29 с),
единственное предупреждение - `unused dependencies: openlogi-permissions`.

## 3. Что осталось (по проверенному факту, не по намерению)

Гейты (все - на `bacb76d7`, свежий прогон 28.12.2026):

- `cargo fmt --all -- --check` - EXIT 1: 98 блоков «Diff in» (в волне 17
  было 93; +5 - новый код `receiver.rs` волны 18: `pair|unpair`).
  Раскладка: `gearport-migrate` 68 (`sandbox.rs` 30, `lgs_plan.rs` 17,
  `wal.rs` 7, `sqlite_ro.rs` 6, `rollback_manifest.rs` 3, `convert.rs` 3,
  `plan.rs` 2), `openlogi-cli` 11 (все `receiver.rs`),
  `gearport-legacy` 9, `gearport-qa` 7 (`fixture_manifests.rs`),
  `openlogi-desktop` 2, `openlogi-core` 1.
- `cargo clippy -p gearport-migrate -p openlogi-cli -p openlogi-device
  --all-targets -- -D warnings` - EXIT 101: 11 ошибок (lib) + 17 (lib test)
  в `gearport-migrate`, набор тот же с волны 16
  (`too_many_lines` 177/100, `Clone::clone`-присваивание,
  `map().unwrap_or_default()`, 5x `collapsible_if`, `let...else`,
  `&PathBuf`->`&Path`, `match`->`if let`, 5x каст `usize`->`u16`/`u32`,
  `to_string`). `openlogi-cli` и `openlogi-device` своих ошибок не дают.
  Борг пред-существующий (с волн 11), не закрыт ни одной волной.
- `packaging/windows/OpenLogi.wxs:166` - по-прежнему `openlogi.exe`;
  `gearport.exe` в MSI не попадает (вынесено за 72 ч, план-ревью L5).
- Хардкод пути `D:\work\gearport\cargo-msvc.cmd` в
  `scripts/demo-dry-run.cmd` - на месте (обёртка нужна для VS-тулчейна).
- `CONVERT_SCHEMA_VERSION = 11` зеркалит `SCHEMA_VERSION`
  (medium `wave12-review`).
- `slot_device_id`-хрупкость (medium `wave13-review`) - не закрывалась.
- Живой запуск `openlogi-desktop.exe` прямо из консоли - stack overflow
  в main (находка `72h-H-w1`, волна 18); требует отдельной диагностики,
  штатный путь - `cargo run -p openlogi-desktop`.

Железо/приёмка:

- G710 на этом ПК не подключён: живое чтение и запись не проверялись;
  USBPcap не установлен (фолбэк волны 9).
- Живая проверка G502 X по чек-листу `g502x-live-checklist.md` §8:
  0 из 8 чекбоксов закрыты (перепроверено 28.12.2026). G502 X LS
  подключён (paired 409f), проверка технически возможна - см. §4.
- Запись на живое G710 по-прежнему запрещена: `encode_*` не сверен
  байт-в-байт против LGS.
- `list` печатает серийник приёмника открытым текстом - расходится с
  `devices --json` (находка `72h-H-w8`, волна 18); в отчётах закрыт
  плейсхолдером, остаются контракт/утилита.
- Отчёты `72h-G*` и `72h-I*` не заведены (блоки G/I окна не выполнялись
  как отдельные отчёты; часть поглощена `72h-итог.md`).

## 4. Ручные проверки, которые нужны

1. G502 X по `g502x-live-checklist.md` §8 (живой, подключён): запустить
   слот-спай, `gearport diag mouse-buttons` (ожидать `slots: 11`,
   11 строк по нажатию), `diag features` (сверить с кассетой
   `g502-x-lightspeed-001`), `diag dpi` (round-trip), `diag battery`,
   затем проверить G-Shift (G8 срабатывает только при зажатом G7)
   и останов спая с откатом.
2. G710: подключить устройство, установить USBPcap, снять лог M1-M3/
   G1-G6/подсветка/игровой режим, прогнать `tools/usbpcap_g710_parse.py
   --fixture`, затем живое чтение через `gearport-legacy`
   (запись - только после байт-в-байт эталона).
3. MSI-пакет: заменить `openlogi.exe` на `gearport.exe` в
   `OpenLogi.wxs`, пересобрать, проверить `gearport.exe` внутри.
4. Сценарий `--sandbox`: проверить поведение `apply -> verify ->
   rollback` на копии `settings.db` (после `701da8b5` и
   `80b29b0d`); находка `wave16-review`: сбойный откат пишется как
   `STATUS_ROLLED_BACK` - проверить, что не воспроизводится.
5. Диагностика direct-запуска `openlogi-desktop.exe` (stack overflow
   из `72h-H-w1`).

## 5. Вердикт

Критерии 1, 2, 3, 5, 6 - закрыты (свежие прогоны на `bacb76d7`,
раздел 2). Критерий 4 - частично: кодовая часть зелёная (299/299),
живая проверка G502 X не выполнена (ручная). Критерий 7 - частично:
0 критических находок в ревью волн 15-17, но гейты `fmt` (98 блоков)
и `clippy` (28 ошибок `gearport-migrate`) красные на текущем HEAD
и отчёты G/I не заведены.

## 6. Откат

`git revert` коммита `wave19: acceptance-update` (затрагивает этот
файл и `72h-итог.md`).