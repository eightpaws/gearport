# Acceptance-map: критерии готовности против факта

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w6`, ветка `wave22/w6`,
HEAD `9b69985a` (merge wave21: wave21/w8) - точка после волны 21.
База критериев: `plan-72h.md` (v3) раздел "Критерии готовности 40-часового
окна", строки 121-129 (доступен по пути
`C:\Users\Greensneak\Documents\Gearport\plan-72h.md`).
Все прогоны в этом документе - свежие, 28.12.2026, на HEAD `9b69985a`,
только через `D:\work\gearport\cargo-msvc.cmd`. Код не менялся.
Предыдущая редакция: волна 20 (`7f67fdcc`, на базе `f05adf59`).
Подробности живых прогонов волн 20-21 - в `docs/reports/72h-J-w6.md`,
`72h-D-w2d.md`, `72h-C-w8g.md`, `72h-H-w4b.md`, `72h-H-w7.md`.

## 1. Таблица: критерий против факта

| # | Критерий (plan-72h.md §Критерии) | Файл / команда | Результат (факт) | Статус |
|---|---|---|---|---|
| 1 | `check --workspace` имеет зафиксированный результат; `test -p openlogi-core` зелёный | `cargo-msvc.cmd check --workspace`; `cargo-msvc.cmd test -p openlogi-core` | check EXIT 0 (10 предупреждений: манифест-сводки, 0 ошибок кода); test EXIT 0, 529 passed, 0 failed (свежий прогон 28.12.2026 на `9b69985a`) | ЗАКРЫТО |
| 2 | WP0 (минимальное переименование), WP0.1 (карта v2), WP1 (replay, feature flags, фазц, прототип differential runner) закрыты | `crates/openlogi-cli/Cargo.toml` (`[[bin]] name = "gearport"`); `docs/GEARPORT-CODE-MAP.md`; `cargo-msvc.cmd test -p gearport-qa` | Бинарь `target/debug/gearport.exe` существует и запускается; карта кода на месте; QA: 35 + 3 + 2 = 40 passed, 0 failed (свежий прогон) | ЗАКРЫТО (с оговорками: `.wxs` пакует `openlogi.exe`; хардкод пути `D:\work\gearport\cargo-msvc.cmd` в `scripts/demo-dry-run.cmd`, `e2e-migrate.cmd`, `build-release.cmd` - приёмка MSI вынесена за 72 ч) |
| 3 | WP2: `gearport devices --json` работает на этом ПК, read-only | `./target/debug/gearport.exe devices --json` | живой прогон 28.12.2026 (волна 20, `72h-J-w6.md` §3): 3 устройства - Lightspeed Receiver 046d:c547, G502 X LS (paired), Logi C310; все `serial: null`, `private_suppressed: true`, `source: "direct"`. На текущем HEAD бинарь не пересобирался в этой сессии - результат зафиксирован по волне 20 | ЗАКРЫТО (read-only) |
| 4 | WP4: PR #2230 перебазирован, тесты на фикстуре зелёные; живая проверка G502 X - по чек-листу | `72h-B-w4.md` (PR #2230 перенесён как `dbc4c77b`); `cargo-msvc.cmd test -p openlogi-cli`; `docs/specs/g502x-live-checklist.md` | `openlogi-cli` 311 passed, 0 failed (свежий прогон); чек-лист `g502x-live-checklist.md` §8 - 0 из 8 чекбоксов закрыты (пересчитано 28.12.2026) | ЧАСТИЧНО: ребейз+тесты да; живая проверка - ручная (см. §4, §6) |
| 5 | WP5: фикстура g710-001 и скелет `gearport-legacy` с чтением; запись - только если успеем и безопасно | `fixtures/devices/g710-001`; `cargo-msvc.cmd test -p gearport-legacy` | Фикстуры на месте; `gearport-legacy`: 68 (lib) + 3 (replay) = 71 passed, 0 failed; `writer.rs` - только симуляция; запись на живое устройство по-прежнему запрещена (нет байт-в-байт эталона, USBPcap не установлен) | ЗАКРЫТО (чтение/симуляция; запись - осознанно не закрыта) |
| 6 | WP7: detect, бэкап, план на реальных G HUB и LGS; секретов в отчётах нет; в конфиг не пишет | `./target/debug/gearport.exe migrate detect --json`; `docs/reports/security-audit.md`; `docs/reports/72h-D-w2d.md` | `gearport-migrate`: 103/103 (102 было, +1 тест `real_lgs_shape_has_unique_targets_and_applies` - волна 21, `9fee639c`); detect на живых G HUB + LGS 9.04.49 прошёл в волне 20 (`72h-J-w6.md` §3); `lgs_plan` исправлен: уникальные цели `profile.json#game-applets/<tag>` и `dpi/{model}/<shiftstate>/...`, план с реальной формы проходит `sandbox::apply` | ЗАКРЫТО (с оговорками: повторный живой e2e по реальному каталогу LGS - ручной шаг) |
| 7 | Нет открытых critical после ревью; отчёты 72h-A..J и итог в `docs/reports/` | `cargo-msvc.cmd fmt --all -- --check`; `cargo-msvc.cmd clippy -p gearport-migrate -p openlogi-cli -p openlogi-device --all-targets -- -D warnings` | `fmt --check` - EXIT 1: 111 блоков «Diff in» (раскладка в §3); `clippy` - EXIT 101: 11 ошибок (lib) + 17 (lib test), все в `gearport-migrate`, `openlogi-cli`/`openlogi-device` своих ошибок не дают; `72h-G*` и `72h-I*` не заведены | ЧАСТИЧНО: гейты fmt/clippy красные на текущем HEAD, отчёты G/I отсутствуют |

## 2. Что закрыто (свежий прогон 28.12.2026, HEAD `9b69985a`)

- Критерий 1: `test -p openlogi-core` - 529/529.
- Критерий 2: WP0 (`gearport`-бинарь), WP1 (QA: 35 + 3 + 2 = 40 тестов -
  реплей фикстур, манифесты, фазц, differential runner) - всё зелёное.
- Критерий 3: `devices --json` живьём (волна 20) - 3 устройства, сериалы
  подавлены (`private_suppressed: true`), `source: "direct"`.
- Критерий 4 (часть): `openlogi-cli` 311/311, фикстура
  `g502-x-lightspeed-001` загружается (тесты QA зелёные).
- Критерий 5: фикстура `g710-001` + `gearport-legacy` 71/71
  (68+3), чтение и симулированная запись с откатом.
- Критерий 6: `migrate detect` живьём на реальном G HUB + LGS
  (9.04.49), 0 секретов в выводе; `gearport-migrate` 103/103
  (+1 тест волны 21 на уникальность целей `lgs_plan`).
- Волна 21: `lgs_plan` исправлен (`9fee639c`) - дубли целей
  `profile.json#game-applets` и `dpi/{model}/...` устранены, цель
  согласована с `id`; регресс-тест на реальной форме (`72h-D-w2d.md`):
  `sandbox::apply` больше не отклоняет план (код 2 закрыт).
  `ReceiverPairingPlan` + симулятор (`d8f27873`): `openlogi-device`
  891 -> 907. `camera-review-fixes` (`500877f2`): `openlogi-camera`
  81 -> 82. `demo-dry-run.cmd` маскирует приватные значения
  (`4181d8ae`); `build-release.cmd` - без машинных данных в манифесте,
  со smoke-тестом (`550b2593`).

Сводка свежих прогонов (все - 0 failed):
`openlogi-core` 529, `gearport-qa` 40 (35+3+2), `gearport-migrate` 103,
`gearport-legacy` 71 (68+3), `openlogi-cli` 311, `openlogi-camera` 82,
`openlogi-device` 907, `gearport-guard` 10. Итого 2053 теста.
Числа волны 20 устарели: `gearport-migrate` 102 -> 103,
`openlogi-camera` 81 -> 82, `openlogi-device` 891 -> 907.

## 3. Гейты - красные на текущем HEAD (факт)

- `cargo fmt --all -- --check` - EXIT 1: 111 блоков «Diff in»
  (волна 20 фиксировала 112 - одно меньше; раскладка, свежий прогон):
  `gearport-migrate` 67, `gearport-guard` 13, `openlogi-cli` 11,
  `gearport-legacy` 9, `gearport-qa` 7, `openlogi-desktop` 2,
  `openlogi-camera` 1, `openlogi-core` 1.
- `cargo clippy -p gearport-migrate -p openlogi-cli -p openlogi-device
  --all-targets -- -D warnings` - EXIT 101: 11 ошибок (lib) + 17
  (lib test), все в `gearport-migrate` (`convert.rs`, `plan.rs`,
  `sqlite_ro.rs`); набор тот же с волны 16, новых от правок волны 21 - 0
  (`72h-D-w2d.md`). `openlogi-cli` и `openlogi-device` своих ошибок
  не дают. Борг пред-существующий (с волн 11), не закрыт ни одной волной.

## 4. Известные HIGH (открыты, код не менялся)

Открытые:

1. GUI stack overflow: прямой запуск `openlogi-desktop.exe` из консоли
   - stack overflow в main (находка `72h-H-w1.md`, волна 18); диагностика
   в работе (flash), штатный путь - `cargo run -p openlogi-desktop`.
2. Красные гейты `fmt` (111 блоков) и `clippy` (28 ошибок
   `gearport-migrate`) - помечены как HIGH-операционные в
   `wave17-review.md`, долг с волн 11-16; волна 21 долг не увеличила.

Закрыто в волне 21:

- `lgs_plan` неприменим на этой машине (6 апплетов LGS давали 6
  идентичных целей `profile.json#game-applets`) - исправлен
  `9fee639c`: уникальные цели по тегу арлеты/`shiftstate`, регресс-тест
  на реальной форме из `e2e-migrate.log`; `apply` больше не отклоняет
  план (код 2) (`72h-D-w2d.md`). Оговорка: живой e2e по реальному
  каталогу LGS не повторялся в этой сессии - ручной шаг (§6.6).
- e2e был доказан только на демо-плане - следствие дефекта `lgs_plan`
  снято тем же фиксом; перечисленные выше оговорки сохраняются.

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
  `72h-H-w8`); волна 21 маскирует его только в `demo-dry-run`-логе
  (`4181d8ae`), в самой CLI-команде - по-прежнему открыто.
- `verify`/`rollback` отсутствуют в CLI-поверхности; e2e ходит через
  контрактный двойник `tools/sandbox_apply.py` (`72h-H-w4.md`
  находка 3).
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
5. Диагностика direct-запуска `openlogi-desktop.exe` (stack overflow,
   `72h-H-w1`) - в работе у flash; после фикса прогнать сценарий
   повторного.
6. Повторный живой e2e (`scripts/e2e-migrate.cmd`) после `lgs_plan`-
   фикса на реальном каталоге LGS - подтвердить, что `apply` проходит
   и на живых данных, не только на тестовой форме.

## 7. Вердикт

Критерии 1, 2, 3, 5, 6 - закрыты (свежие прогоны на `9b69985a`,
раздел 2; с оговорками по MSI и живому e2e). Критерий 4 - частично:
кодовая часть зелёная (311/311), живая проверка G502 X не выполнена
(ручная). Критерий 7 - частично: 0 критических находок в ревью, но
гейты `fmt` (111 блоков) и `clippy` (28 ошибок `gearport-migrate`)
красные на текущем HEAD, отчёты G/I не заведены, 2 открытых HIGH
(раздел 4: GUI stack overflow - в работе у flash; fmt/clippy).

## 8. Откат

`git revert` коммита `wave22: acceptance-wave21` (затрагивает этот
файл и `72h-итог.md`).