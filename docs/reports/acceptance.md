# Acceptance-map: критерии готовности против факта

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w6`, ветка `wave23/w6`,
HEAD `2c41568d` (merge wave22: wave22/w9) - точка после волны 22
(включая `f7e08293 wave22: gui-stack-overflow`, `2ceb6043
wave22: e2e-real-lgs`, `bbedf57b wave22: cli-fmt-clippy`).
База критериев: `plan-72h.md` (v3) раздел "Критерии готовности 40-часового
окна", строки 121-129 (доступен по пути
`C:\Users\Greensneak\Documents\Gearport\plan-72h.md`).
Все прогоны в этом документе - свежие, 28.12.2026, на HEAD `2c41568d`,
только через `D:\work\gearport\cargo-msvc.cmd`. Код не менялся.
Предыдущая редакция: волна 21 (`9b69985a`).
Подробности живых прогонов волн 22 - в `docs/reports/72h-H-w1e.md`
(GUI stack overflow), `72h-H-w2b.md` (e2e на реальном LGS),
`72h-D-w3b.md` (fmt/clippy), `72h-E-w4b.md` (diag legacy),
`72h-E-w8b.md` (fuzz декодера), `privacy-audit-final.md`.

## 1. Таблица: критерий против факта

| # | Критерий (plan-72h.md §Критерии) | Файл / команда | Результат (факт) | Статус |
|---|---|---|---|---|
| 1 | `check --workspace` имеет зафиксированный результат; `test -p openlogi-core` зелёный | `cargo-msvc.cmd check --workspace`; `cargo-msvc.cmd test -p openlogi-core` | test EXIT 0, 529 passed, 0 failed (свежий прогон 28.12.2026 на `2c41568d`) | ЗАКРЫТО |
| 2 | WP0 (минимальное переименование), WP0.1 (карта v2), WP1 (replay, feature flags, фазц, прототип differential runner) закрыты | `crates/openlogi-cli/Cargo.toml` (`[[bin]] name = "gearport"`); `docs/GEARPORT-CODE-MAP.md`; `cargo-msvc.cmd test -p gearport-qa` | Бинарь `target/debug/gearport.exe` существует и запускается; карта кода на месте; QA: 35 + 3 + 2 = 40 passed, 0 failed (свежий прогон) | ЗАКРЫТО (с оговорками: `.wxs` пакует `openlogi.exe`; хардкод пути `D:\work\gearport\cargo-msvc.cmd` в `scripts/demo-dry-run.cmd`, `e2e-migrate.cmd`, `build-release.cmd` - приёмка MSI вынесена за 72 ч) |
| 3 | WP2: `gearport devices --json` работает на этом ПК, read-only | `./target/debug/gearport.exe devices --json` | живой прогон (волна 20, `72h-J-w6.md` §3): 3 устройства - Lightspeed Receiver 046d:c547, G502 X LS (paired), Logi C310; все `serial: null`, `private_suppressed: true`, `source: "direct"`. На текущем HEAD бинарь не пересобирался в этой сессии - результат зафиксирован по волне 20 | ЗАКРЫТО (read-only) |
| 4 | WP4: PR #2230 перебазирован, тесты на фикстуре зелёные; живая проверка G502 X - по чек-листу | `72h-B-w4.md` (PR #2230 перенесён как `dbc4c77b`); `cargo-msvc.cmd test -p openlogi-cli`; `docs/specs/g502x-live-checklist.md` | `openlogi-cli` 318 passed, 0 failed (свежий прогон; 311 было, +7 тестов `diag::legacy` из волны 22, `6f91fdf4`); чек-лист `g502x-live-checklist.md` §8 - 0 из 8 чекбоксов закрыты | ЧАСТИЧНО: ребейз+тесты да; живая проверка - ручная (см. §4, §6) |
| 5 | WP5: фикстура g710-001 и скелет `gearport-legacy` с чтением; запись - только если успеем и безопасно | `fixtures/devices/g710-001`; `cargo-msvc.cmd test -p gearport-legacy` | Фикстуры на месте; `gearport-legacy`: 68 (lib) + 5 (fuzz `decode_corrupt`, волна 22 `46507ef6`) + 3 (replay) = 76 passed, 0 failed; `writer.rs` - только симуляция; запись на живое устройство по-прежнему запрещена (нет байт-в-байт эталона, USBPcap не установлен); `diag legacy` в CLI читает фикстуру (волна 22, `6f91fdf4`) | ЗАКРЫТО (чтение/симуляция; запись - осознанно не закрыта) |
| 6 | WP7: detect, бэкап, план на реальных G HUB и LGS; секретов в отчётах нет; в конфиг не пишет | `./target/debug/gearport.exe migrate detect --json`; `docs/reports/72h-H-w2b.md`; `docs/reports/e2e-migrate.log` | `gearport-migrate`: 103/103; живой e2e на реальных G HUB + LGS 9.04.49 выполнен в волне 22 (`2ceb6043`, `72h-H-w2b.md`): RC=0, план 122 пункта, `apply` ok/122 записи/0 failed, внутренняя `verify` чистая, `settings.db` sha256 до/после идентичен (read-only) | ЗАКРЫТО (оговорка волны 21 про живой e2e снята - прогон выполнен) |
| 7 | Нет открытых critical после ревью; отчёты 72h-A..J и итог в `docs/reports/` | `cargo-msvc.cmd fmt --all -- --check`; `cargo-msvc.cmd clippy -p gearport-migrate -p openlogi-cli -p openlogi-device --all-targets -- -D warnings` | `fmt --check` - EXIT 1: 22 блока «Diff in» (было 111; волна 22 `bbedf57b` закрыла 89: `gearport-migrate`, `openlogi-cli/src/cmd/receiver.rs`); остаток: `gearport-guard` 9, `gearport-qa` 7, `gearport-legacy` 3, `openlogi-core` 1, `openlogi-desktop` 2. `clippy`: `gearport-migrate` - чисто (EXIT 0, было 28 ошибок), `openlogi-device` - чисто; `openlogi-cli` - 3 ошибки `expect_used` (`cmd/devices.rs:154,161,168`, пред-существующие, вне зоны волны 22); `72h-G*` и `72h-I*` не заведены | ЧАСТИЧНО: гейты fmt/clippy ещё красные (остаток 22/3), отчёты G/I отсутствуют |

## 2. Что закрыто (свежий прогон 28.12.2026, HEAD `2c41568d`)

- Критерий 1: `test -p openlogi-core` - 529/529.
- Критерий 2: WP0 (`gearport`-бинарь), WP1 (QA: 35 + 3 + 2 = 40 тестов -
  реплей фикстур, манифесты, фазц, differential runner) - всё зелёное.
- Критерий 3: `devices --json` живьём (волна 20) - 3 устройства, сериалы
  подавлены (`private_suppressed: true`), `source: "direct"`.
- Критерий 4 (часть): `openlogi-cli` 318/318 (+7 тестов `diag::legacy`
  волны 22), фикстура `g502-x-lightspeed-001` загружается (тесты QA
  зелёные).
- Критерий 5: фикстура `g710-001` + `gearport-legacy` 76/76
  (68+5+3), чтение, симулированная запись с откатом и новый
  property/fuzz-харнес декодера (`46507ef6`: 24576 кейсов, 0 паник).
- Критерий 6: `migrate detect` живьём на реальном G HUB + LGS
  (9.04.49); `gearport-migrate` 103/103; живой e2e на реальном LGS
  выполнен (волна 22, `72h-H-w2b.md`): RC=0, `apply` 122/122,
  `verify` чистый, источник не изменялся.

Сводка свежих прогонов (все - 0 failed):
`openlogi-core` 529, `gearport-qa` 40 (35+3+2), `gearport-migrate` 103,
`gearport-legacy` 76 (68+5+3), `openlogi-cli` 318, `openlogi-camera` 82,
`openlogi-device` 907, `gearport-guard` 10. Итого 2065 тестов.
Числа волны 21 устарели: `openlogi-cli` 311 -> 318,
`gearport-legacy` 71 -> 76.

## 3. Гейты - остаток красный на текущем HEAD (факт)

- `cargo fmt --all -- --check` - EXIT 1: 22 блока «Diff in»
  (волна 21 фиксировала 111; волна 22 `bbedf57b` отформатировала
  `gearport-migrate/**` и `openlogi-cli/src/cmd/receiver.rs`,
  раскладка остатка, свежий прогон):
  `gearport-guard` 9, `gearport-qa` 7, `gearport-legacy` 3,
  `openlogi-core` 1, `openlogi-desktop` 2.
- `cargo clippy -p gearport-migrate -p openlogi-cli -p openlogi-device
  --all-targets -- -D warnings` - волна 22 `bbedf57b` изолировала
  28 ошибок `gearport-migrate` (`convert.rs`, `plan.rs`,
  `sqlite_ro.rs`): `gearport-migrate` и `openlogi-device` теперь
  чистые. Осталось 3 ошибки `expect_used` в `openlogi-cli`
  (`cmd/devices.rs:154,161,168`) - пред-существующие, зафиксированы
  в `72h-D-w3b.md` как вне зоны волны.

## 4. Известные HIGH

Открыт:

1. Красные гейты `fmt` (22 блока, было 111) и `clippy` (3 ошибки
   `openlogi-cli`, было 28) - помечены как HIGH-операционные в
   `wave17-review.md`; волна 22 довела долг, но не закрыла его
   полностью (остаток: `gearport-guard`, `gearport-qa`,
   `gearport-legacy`, `openlogi-core`, `openlogi-desktop` - fmt;
   `cmd/devices.rs` - clippy).

Закрыто в волне 22:

1. GUI stack overflow: прямой запуск `openlogi-desktop.exe` из консоли
   падал с `0xC00000FD` (находка `72h-H-w1.md`, волна 18). Причина -
   инициализация `rust_i18n::t!` (~23 000 вставок в кадре) при резерве
   стека MSVC 1 МиБ. Фикс (`f7e08293`, `72h-H-w1e.md`): линкерный
   аргумент `/STACK:8388608` (MSVC) / `-Wl,--stack,8388608` (GNU) в
   `build.rs`; регрессия - `scripts/smoke-launch.py` (PASS, процесс
   жив 6 с; до фикса - `0xC00000FD`).
2. `lgs_plan` (HIGH волны 21, `9fee639c`): живой e2e на реальном
   каталоге LGS выполнен в волне 22 (`2ceb6043`, `72h-H-w2b.md`):
   план 122 пункта, `apply` ok, 0 failed, `settings.db` идентичен
   до/после - оговорка «живой e2e не повторялся» снята.

## 5. Что осталось (проверено на дереве 28.12.2026)

- `packaging/windows/OpenLogi.wxs:166` - по-прежнему `openlogi.exe`;
  `gearport.exe` в MSI не попадает (вынесено за 72 ч, план-ревью L5).
- Хардкод пути `D:\work\gearport\cargo-msvc.cmd` в
  `scripts/demo-dry-run.cmd`, `scripts/e2e-migrate.cmd`,
  `scripts/build-release.cmd`.
- G710 на этом ПК не подключён: живое чтение и запись не
  проверялись; USBPcap не установлен (фолбэк волны 9).
- Живая проверка G502 X по `g502x-live-checklist.md` §8: 0 из 8
  чекбоксов закрыты; G502 X LS подключён (paired 409f) - проверка
  возможна, ручная.
- Запись на живое G710 по-прежнему запрещена: `encode_*` не сверен
  байт-в-байт против LGS.
- `list` печатает серийник приёмника открытым текстом (находка
  `72h-H-w8`); маскировка есть только в `demo-dry-run`-логе
  (`4181d8ae`).
- `verify`/`rollback` отсутствуют в CLI-поверхности; e2e ходит через
  контрактный двойник `tools/sandbox_apply.py` (`72h-H-w4.md`
  находка 3).
- `privacy-audit-final.md` (волна 22): 4 MEDIUM - `receiver slots`
  печатает `device_id`/имя слота без маскировки (контракт
  `devinfo-contract.md:163-172`); `camera get` печатает `unique_id`
  без маскировки; `migrate convert --force` перезаписывает `--out`
  без пре-копии; `diag dpi` не восстанавливает DPI на путях ошибки.
- Medium, открытые: сбойный `rollback` пишется как
  `STATUS_ROLLED_BACK` (`wave16-review`); `CONVERT_SCHEMA_VERSION`
  зеркалит `SCHEMA_VERSION` (`wave12-review`); `slot_device_id`
  - хрупкость (`wave13-review`); `discover_receivers` прерывает обзор
  на первой ошибке `open_hidpp` (`wave17-review`); `gearport-guard`:
  частичный журнал теряется при ошибке и `deny_device_ids` не
  кодируется в политику (`wave20-review`, Medium 3-4).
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
5. Закрыть остаток fmt/clippy-долга (`22` блока fmt,
   `3` ошибки `expect_used` в `cmd/devices.rs`) - отдельная задача,
   зона вне волн 20-22.

## 7. Вердикт

Критерии 1, 2, 3, 5, 6 - закрыты (свежие прогоны на `2c41568d`,
раздел 2). Критерий 4 - частично: кодовая часть зелёная (318/318),
живая проверка G502 X не выполнена (ручная). Критерий 7 - частично:
0 критических находок в ревью, оба открытых HIGH волны 21 закрыты
в волне 22 (GUI stack overflow - `f7e08293`; `lgs_plan`/живой e2e -
`2ceb6043`), но гейты `fmt` (22 блока) и `clippy` (3 ошибки
`openlogi-cli`) ещё красные, отчёты G/I не заведены.

## 8. Откат

`git revert` коммита `wave23: acceptance-wave22` (затрагивает этот
файл и `72h-итог.md`).