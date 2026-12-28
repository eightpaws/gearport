# Acceptance-map: критерии готовности 40-часового окна против факта

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w6`, ветка `wave17/w6`,
HEAD `179ea8c0` (merge wave16: wave16/w8).
База критериев: `plan-72h.md` (v3) раздел "Критерии готовности 40-часового
окна", строки 121-129 (доступен по пути
`C:\Users\Greensneak\Documents\Gearport\plan-72h.md`).
Все прогоны в этом документе - свежие, 28.12.2026, на HEAD `179ea8c0`,
только через `D:\work\gearport\cargo-msvc.cmd`. Код не менялся.

## 1. Таблица: критерий против факта

| # | Критерий (plan-72h.md §Критерии) | Файл / команда | Результат (факт) | Статус |
|---|---|---|---|---|
| 1 | `check --workspace` имеет зафиксированный результат; `test -p openlogi-core` зелёный | `cargo-msvc.cmd check --workspace`; `cargo-msvc.cmd test -p openlogi-core` | check EXIT 0 (1 м 21 с, 5 манифест-предупреждений, 0 ошибок кода); test EXIT 0, 529 passed, 0 failed | ЗАКРЫТО |
| 2 | WP0 (минимальное переименование), WP0.1 (карта v2), WP1 (replay, feature flags, фазц, прототип differential runner) закрыты | `crates/openlogi-core/src/brand.rs` (APP_ID `org.gearport.gearport`, APP_NAME `Gearport`); `crates/openlogi-cli/Cargo.toml` (`[[bin]] name = "gearport"`); `docs/GEARPORT-CODE-MAP.md` (v5); `cargo-msvc.cmd build -p openlogi-cli --bin gearport`; `cargo-msvc.cmd test -p gearport-qa` | Бинарь `gearport` собрался (EXIT 0, 1 м 29 с); карта v5 на месте; QA: 35 (lib) + 3 (манифесты фикстур) + 2 (реплей G710) = 40 passed, 0 failed; фазц-цель `crates/gearport-qa/src/fuzz.rs` (`c8d59ad1`); `crates/gearport-qa/src/differential.rs` + `tools/differential_runner.py` на месте | ЗАКРЫТО (с оговорками: `.wxs` пакует `openlogi.exe`, `scripts/demo-dry-run.cmd` с хардкод-путём - отдельная приёмка MSI вынесена за 72 ч) |
| 3 | WP2: `gearport devices --json` работает на этом ПК, read-only | `./target/debug/gearport.exe devices --json` | EXIT 0; 3 устройства: receiver 046d:c547 (Lightspeed), paired 046d:409f (G502 X LS), camera 046d:081b (C310); `private_suppressed: true`, `source: "direct"`; G710 на ПК не подключён (зафиксировано) | ЗАКРЫТО (read-only) |
| 4 | WP4: PR #2230 перебазирован, тесты на фикстуре зелёные; живая проверка G502 X - по чек-листу | `72h-B-w4.md` (PR #2230 подтянут, перенесён как `dbc4c77b`); `crates/openlogi-core/src/binding/gaming.rs` (11 слотов); `cargo-msvc.cmd test -p openlogi-cli` (282 passed); `docs/specs/g502x-live-checklist.md` | Ребейз и тесты - зелёные (282/282, фикстура `g502-x-lightspeed-001` загружается в `fixture_manifests`); чек-лист `g502x-live-checklist.md` §8 - весь чекбоксы пустые, живая проверка не выполнена | ЧАСТИЧНО: ребейз+тесты да; живая проверка - ручная (см. §3) |
| 5 | WP5: фикстура g710-001 и скелет `gearport-legacy` с чтением; запись - только если успеем и безопасно | `fixtures/devices/g710-001`, `fixtures/raw-hid/g710-001`; `cargo-msvc.cmd test -p gearport-legacy` | Фикстуры на месте; `gearport-legacy`: 68 (lib) + 3 (replay) = 71 passed, 0 failed; `writer.rs` - только симуляция (WritePlan/SimulatedDevice); запись на живое устройство по-прежнему запрещена (нет байт-в-байт эталона, USBPcap не установлен) | ЗАКРЫТО (чтение/симуляция; запись - осознанно не закрыта) |
| 6 | WP7: detect, бэкап, план на реальных G HUB и LGS; секретов в отчётах нет; в конфиг не пишет | `./target/debug/gearport.exe migrate detect --json`; `migrate plan --source ghub --json`; `crates/gearport-migrate/src/backup.rs`, `sandbox.rs`; `docs/reports/security-audit.md` | detect: EXIT 0, G HUB present (`settings.db` 90112 байт), LGS 9.04.49, `registry_key_present: true`, `secret_values_ignored: 0`; plan: EXIT 0, 14189 байт, `grep secret|token|password` - 0 совпадений; бэкап с SHA-256 в `backup.rs` + `demo-dry-run.log`; `conflict_ghub_lgs: true` зафиксирован; песочница - растяжимая цель, реализована (`f8fe56a1`) | ЗАКРЫТО (с MEDIUM-находкой `security-audit` - песочница, см. §4) |
| 7 | Нет открытых critical после ревью; отчёты 72h-A..J и итог в `docs/reports/` | `docs/reports/wave15-review.md` (открытых Critical/High - 0); `ls docs/reports/ | grep 72h-`; `cargo-msvc.cmd fmt --all -- --check`; `cargo-msvc.cmd clippy -p gearport-migrate -p gearport-legacy -p gearport-qa -p openlogi-cli --all-targets -- -D warnings` | Ревью: 0 critical; но `fmt --check` - EXIT 1, 76 блоков в 15 файлах; `clippy` - EXIT 101: `gearport-migrate` 11 ошибок (lib) + 17 (lib test) (`plan.rs`, `sqlite_ro.rs`), остальные три крейта зелёные; отчёты: A, B(w1..w8e), C(w1..w10c), D(w1..w8, live), E(w2..w9, w2b, w7, w8), F-live, H-w2, итог - на месте; `72h-G*` и `72h-I*` не найдены | ЧАСТИЧНО: критериев в отчётах нет, но гейты fmt/clippy красные и отчёты G/I отсутствуют |

## 2. Что закрыто

- Критерий 1: свежий `check --workspace` (EXIT 0) и `test -p openlogi-core`
  (529/529) на текущем HEAD.
- Критерий 2: WP0 (бинарь `gearport`, брендинг `brand.rs`), WP0.1 (карта
  кода v5), WP1 (40 тестов QA: реплей фикстур, манифесты, фазц-цель,
  прототип differential runner) - свежий прогон, всё зелёное.
- Критерий 3: `gearport devices --json` живьём на этом ПК, 3 устройства,
  приватные поля подавлены, источник `direct` (агента на ПК нет).
- Критерий 4 (часть): PR #2230 перебазирован, тесты крейта 282/282,
  фикстура `g502-x-lightspeed-001` проходит.
- Критерий 5: фикстура `g710-001` + `gearport-legacy` 71/71 тестов,
  чтение и симулированная запись с откатом.
- Критерий 6: `migrate detect` и `migrate plan` живьём на реальном
  G HUB (9.04.49 + LGS), 0 секретов в выводе, `convert` в CLI (282).

Прочие свежие прогоны на этом HEAD: `gearport-migrate` 100/100,
`openlogi-cli` 282/282, `gearport-legacy` 71/71 (68+3),
`gearport-qa` 40/40 (35+3+2).

## 3. Что осталось (по проверенному факту, не по намерению)

Гейты (все - на текущем HEAD, свежий прогон этого окна):

- `cargo fmt --all -- --check` - EXIT 1: 76 блоков «Diff in»
  (`gearport-migrate`: `plan.rs`, `sandbox.rs`, `sqlite_ro.rs`, `wal.rs`,
  `lgs_plan.rs`, `convert.rs`; `openlogi-cli`: `main.rs:9`
  и обв. волн 11; `gearport-qa`: `fixture_manifests.rs`;
  `gearport-legacy`: `session.rs`; `openlogi-desktop`: 2 файла).
  Борг вырос с 79 (06c5acdc) до 76 - фактически сократился, но гейт
  красный и CI-паритет ломается.
- `cargo clippy -p gearport-migrate -p gearport-legacy -p gearport-qa
  -p openlogi-cli --all-targets -- -D warnings` - EXIT 101:
  `gearport-migrate` 11 (lib) + 17 (lib test) ошибок: `too_many_lines`
  (177/100), `assigning Clone::clone`, `map().unwrap_or_default()`,
  `if`-склеивание (5), `let...else`, `&PathBuf`->`&Path`, `match`->`if let`,
  касты `usize`->`u16`/`u32` (5), `to_string`. `gearport-legacy`,
  `gearport-qa`, `openlogi-cli` - зелёные.
- `packaging/windows/OpenLogi.wxs:166` - по-прежнему `openlogi.exe`;
  `gearport.exe` в MSI не попадает (вынесено за 72 ч, план-ревью L5).
- Хардкод пути `D:\work\gearport\cargo-msvc.cmd` в
  `scripts/demo-dry-run.cmd` (стр. 7, 26).
- `CONVERT_SCHEMA_VERSION = 11` зеркалит `SCHEMA_VERSION`
  (medium `wave12-review`), `slot_device_id`-хрупкость (medium
  `wave13-review`, волна 14 не трогала).
- `security-audit.md` находка 1 (MEDIUM, `ensure_sandbox`):
  односторонняя/неканонизированная проверка пересечения - открыта.

Железо/приёмка:

- G710 на этом ПК не подключён: живое чтение и запись не проверялись;
  USBPcap не установлен (фолбэк волны 9 - отчёт `41d8b43d`).
- Живая проверка G502 X по чек-листу `g502x-live-checklist.md` §8:
  все чекбоксы пустые. G502 X LS подключён (paired 409f), проверка
  технически возможна - см. §4.
- Запись на живое G710 по-прежнему запрещана: `encode_*` не сверен
  байт-в-байт против LGS.
- Отчёты `72h-G*` и `72h-I*` не заведены (блоки G/I окна в этом
  ветках не выполнялись как отдельные отчёты; часть контента поглощена
  `72h-итог.md`).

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
4. Сценарий `--sandbox`: проверить MEDIUM-находку `security-audit`
   (пересечение путей песочницы) и поведение `apply -> verify -> rollback`
   на копии `settings.db`.
5. Ревью диффов волн 16-17: отчёта `wave16-review` нет - нужен
   ревьюер на `c92e80d2..179ea8c0`.

## 5. Вердикт

Критерии 1, 2, 3, 5, 6 - закрыты (свежие прогоны этого окна, раздел 2).
Критерий 4 - частично: кодовая часть зелёная, живая проверка G502 X
не выполнена (ручная). Критерий 7 - частично: 0 critical в ревью,
но гейты `fmt`/`clippy` красные на текущем HEAD и отчёты G/I
не заведены.

## 6. Откат

`git revert` коммита `wave17: acceptance-map` (затрагивает только этот
файл).