# Волна 54: аудит состояния и открытых пунктов (T16)

Дата: 30.12.2026, ~00:35 MSK. Worktree `D:\work\gearport-wt\w16`, ветка
`wave54/w16`, база `3235c9d6` (merge wave53/team: wave53/w8).

Аудит - только чтение и фиксация состояния; код не менялся, сборка не
запускалась. Метод: `git`/`grep`/`sed`/`wc` по рабочим деревьям w1..w16
и по отчётам `docs/reports/team-72h/`.

## 1. Базовое состояние волны

- Все ветки `wave54/w1..w16` указывают на `3235c9d6`, кроме `wave54/w3`
  (`5024df91`, влита в `develop` как `d9e67978` - «merge wave54:
  wave54/w3», 00:23 MSK).
- Ветки `wave54/w1`, `w2`, `w4..w15` - на базе волны 53, без новых
  коммитов и без незакоммиченных файлов (проверено `git status` в
  каждом worktree).
- Логи сессий `scratch/wave54/w1.log..w15.log` пишутся до ~00:27
  MSK: потоки w1-w15 в работе.

Итог: из 16 задач волны 54 закоммичена и влита одна - T3 (MSI).
Реализации T1, T2, T4-T15 на данный момент нет (см. таблицу ниже).

## 2. Оценка T1-T15 по критериям плана v2 (`plan-72h-0.1.x-v2.md` §4)

| # | Критерий (план v2) | Проверка на дереве (00:31 MSK) | Статус |
|---|---|---|---|
| T1 | URL `eightpaws/gearport`, версия 0.1.0, тест brand | `brand.rs:21-25` - `AprilNEA/OpenLogi`; `Cargo.toml:48` - `0.9.2`; нет тестов | не начата |
| T2 | нет `openlogi`/`prism`; иконки в exe/трее/MSI | `design/icon/` - только `openlogi*`/`openlogi-prism*`; `design/icon/gearport/` нет; `xtask/src/icon.rs` Windows-путь под вопросом | не начата |
| T3 | 0.1.0 ставится поверх 0.9.2 | в `w3` (влито): `packaging/windows/OpenLogi.wxs:64` - `<MajorUpgrade AllowSameVersionUpgrades="yes" AllowDowngrades="yes" .../>`; на `w16` до мержа - старая строка 59 | код готов, ВМ/приёмка - дневной блок |
| T4 | `GEARPORT_PERF=1` пишет этапы; замер старта; CPU idle | `GEARPORT_PERF` = 0 вхождений; `crates/openlogi-core/src/perf.rs` отсутствует; `CAMERA_SCAN_PERIOD` 2 с (`runtime.rs:33`) | не начата |
| T5 | `devices` печатает G710+; тест | `grep c24d` по `openlogi-device-registry` = 0; `g710.rs` в реестре нет | не начата |
| T6 | mock-тесты `Status`/`Backup`/`confirm=false` | `features/g710/`, `state/g710.rs`, `windows/details/g710/` отсутствуют; `G710Request` в `openlogi-desktop` = 0 вызовов | не начата |
| T7 | `wire_format` зелёный, бэкап+reload, атомарно | `MigrateRequest` (`ipc.rs:1325-1364`) = 7 вариантов, `Commit` нет; `PROTOCOL_VERSION = 49` (`ipc.rs:209`) | не начата |
| T8 | UI-тест с mock, откат доступен, ошибки читаемы | `windows/import_wizard.rs` = 1573 строки (как в `desktop-ux.md`); `MigrateRequest::Commit` = 0 | не начата |
| T9 | белый список, dry-run, журнал, тесты | `crates/gearport-guard/src/vendor_process.rs` отсутствует | не начата |
| T10 | 3 кнопки, подписи capabilities, RU-тексты | без коммита; `home.rs` в базе | не начата |
| T11 | пустое состояние, слоты свободен/занят, тесты | без коммита | не начата |
| T12 | тесты на моках, `--json` | `heal` = 0 в `openlogi-device/src/pairing/`, `cmd/receiver.rs` | не начата |
| T13 | лимит байт; тесты | `MAX_TOTAL_BYTES` = 0; кэш по слотам `MAX_SCALED_CACHE_ENTRIES=128/64/32` (`images.rs:515-517`) - база | не начата |
| T14 | тесты `decode/encode/control/session` | без коммита | не начата |
| T15 | понятные шаги владельца, RU | без коммита (лог w15 показывает работу) | не начата |
| T16 | этот отчёт (аудит) | пишется | в работе |

## 3. Открытые P0/P1/P2, не вошедшие в волну 54

Из восьми отчётов `docs/reports/team-72h/` (все прочитаны):

### P0 - блокееры релиза 0.1.x

1. **MSI `0.9.2 -> 0.1.0`** (`qa-release.md` §4.3/§6, Q6):
   код - готов (T3, `AllowDowngrades="yes"`); ВМ/приёмка «установка
   поверх 0.9.2» и «автообновление 0.1.0 -> 0.1.1» - дневной блок
   Блока 2, в волну 54 не входит.
2. **G710+ живая запись** (`devices-protocols.md` §4 P0 #1,4,7,8):
   USBPcap-сценарии A-G, живой прогон фич 6/8/9, эталон -
   владелец/DUT на месте; волна 54 не покрывает.
3. **perf-бюджеты на ПК владельца** (`qa-release.md` QA-12,
   `perf-memory.md` §5): `perf-0.1.x.md` с фактическими числами
   (старт, отклик, кадр, RAM, CPU) - только на основной машине,
   вне волны 54.
4. **`0.1.x` апгрейд страницы релизов**: теги `v0.1.0-alpha` и
   публикация MSI - вне волны 54, по решению владельца (праздник).
5. **9 x P3 из волн 50** (`wave50-triage.md`): w6-1/2/3, w7-1/2,
   LOW-2/3/5/6 - открыты, в T-задачи волны 54 не включены
   (`qa-release.md` QA-14 просит закрыть или перенести).
6. **`check_for_updates`/`auto_install_updates` по дефолту ВКЛЮЧENЫ**
   (`perf-memory.md` §1, §7): решение владельца; в T-задачи не
   входит.

### P1 - полезно, не блокер

7. **Модуль `GamingLayout` G-Shift** (`devices-protocols.md` P1 #9,
   6 ч) - вне волны 54.
8. **`pairing_slots()` для c547** (P1 #10, 2 ч), авто-проверка
   «живого» C547 + чек-лист (P1 #11, 3 ч), `MIRROR_ENABLE`
   (P1 #12, 2 ч, после захвата), тест `GamingLayout` #4
   (P1 #13, 1 ч) - вне волны 54.
9. **Ночные QA-прогоны** (`qa-release.md` §3.1, §6: QA-1, QA-2,
   QA-3, QA-5, QA-7, QA-8, QA-9, QA-15): fixture-реплей,
   `e2e-migrate`, GUI-мок + скриншоты, ВМ, теги/скрипты -
   вне T-задач волны 54.
10. **`guard` ВМ-проверка** (`migration-guard.md` §4, задачи
    5/7: `SearchOrderConfig`, `046d`-гейт, `Start=4`,
    `guard-vm-check.ps1`) - вне волны 54.
11. **`convert` LGS -> TOML и конфликт источников в `plan_lgs`**
    (`migration-guard.md` §1.2 #4/#5) - вне T7/T8 волны 54.

### P2/P3 - после релиза

12. `guard-LOW-1..6` (часть - ВМ), `migrate-INFO-9`,
    `desktop-I10` (макросы), `ipc-N1..N3`
    (`bugs-summary.md` Итог после волны 49) - открыты.
13. `G600` чтение профилей/DPI, Гарнитуры/камера-управление,
    второй вендор (WP8+) - вне 0.1.x.

## 4. Проверка цитат и строк (grep/sed по текущему дереву)

Все цитаты проверялись терминалом на `3235c9d6` (w16), если не
сказано иное:

- `packaging/windows/OpenLogi.wxs:59` (до вложения T3) -
  `<MajorUpgrade AllowSameVersionUpgrades="yes" DowngradeErrorMessage=.../>`;
  на `w3` (после) - строка 64 с `AllowDowngrades="yes"`.
- `openlogi-desktop/src/runtime.rs:33` -
  `const CAMERA_SCAN_PERIOD: Duration = Duration::from_secs(2);`
  (таймеры `:167`, `:208`).
- `openlogi-desktop/src/services/assets/images.rs:515-517` -
  `MAX_SCALED_CACHE_ENTRIES: 128`, `MAX_DECODED_SOURCES: 64`,
  `MAX_FALLBACK_ENTRIES: 32`.
- `openlogi-core/src/brand.rs:21,23,25` - `REPO_URL`,
  `HELP_URL`, `RELEASES_URL` = `AprilNEA/OpenLogi`.
- `openlogi-ipc/src/ipc.rs:209` - `pub const PROTOCOL_VERSION: u32 = 49;`.
- `openlogi-ipc/src/ipc.rs:1325-1364` - `MigrateRequest` = 7
  вариантов (`Detect`, `DetectBoth`, `Plan`, `Apply`, `Verify`,
  `Rollback`, `Status`); `Commit` отсутствует.
- `openlogi-ipc/src/ipc.rs:1389` - `G710Request` существует.
- `Cargo.toml:48` - `version = "0.9.2"`.
- `openlogi-desktop/src/windows/import_wizard.rs` = 1573 строки.
- `grep c24d` по `openlogi-device-registry` = 0 совпадений.
- `G710Request`/`run_g710` в `openlogi-desktop` = 0 вызовов.
- `GEARPORT_PERF` = 0 вхождений во всём `crates/`+`scripts/`.
- `MAX_TOTAL_BYTES` = 0; `vendor_process.rs`, `perf.rs`,
  `features/g710/`, `state/g710.rs`, `windows/details/g710/`,
  `design/icon/gearport/` - отсутствуют.
- `git`: `wave54/w3` = `5024df91` (влита в `develop` `d9e67978`);
  остальные `wave54/wN` = `3235c9d6`.

## 5. Риски

1. **Состояние - срез момента, не финал.** Потоки w1-w15 активны
   (логи до 00:27); оценка «не начата» = на момент аудита, а не
   приговор волне.
2. **T3 влит, остальных нет** - риск разрыва при мерже: волна 54
   без T1 (версия/бренд) и T4 (GEARPORT_PERF) не даёт приёмки
   Блока A даже после мержа остальных веток.
3. **IPC-гонка T7/T8.** `MigrateRequest::Commit` + `wire_format`
   (одна строка `v50` по `openlogi-ipc/AGENTS.md`) и мастер
   импорта - это два потока в `ipc.rs`/`import_wizard.rs`; в
   T8 `Commit` ещё нет (план v2 §5 - мерж по одной ветке).
4. **Семвер-понижение НЕ решено MSI-фиксом полностью.** Даже
   `AllowDowngrades` не делает `0.1.0 > 0.9.2`: автообновление
   с 0.9.2 на 0.1.0 молчит (`qa-release.md` §4.2); ручной
   переустановки поверх 0.9.2 - номер один сценарий (план v2).
5. **Живые блоки не закрыты волной 54**: USBPcap G710+,
   `receiver` на живом слоте, `guard` на ВМ, замеры на ПК
   владельца - всё это по-прежнему дневной/владельческий блок.
6. **Открытый долг P3: 9 x P3 + `migrate-INFO-9`/`desktop-I10`/
   `ipc-N1..N3`/`guard-LOW-1..6`** - в гейт 0.1.x не входят,
   но `qa-release.md` QA-14 требует решения (закрыть/перенести
   с причиной).

## 6. Итог

- Реализовано и влито: **T3** (`5024df91`, `AllowDowngrades="yes"`).
- Не начато (по состоянию на 00:31 MSK): T1, T2, T4-T15 (14 задач
  из 16).
- Открытые P0 (не покрыты волной 54): MSI/ВМ-приёмка + автообновлении
  `0.1.0->0.1.1`, G710+ USBPcap/живая запись, перф-бюджеты
  на ПК владельца, `0.1.x` апгрейд релизов, 9 x P3,
  `check_for_updates` по дефолту.
- Открытые P1/P2/P3: см. раздел 3.
- Критерий B: все гейты (tree, и тест-количество) - в этом
  отчёте не выполнялись (аудит только чтение); для зелёного
  гейта нужен прогон `cargo-msvc.cmd` и фикс в логах
  (`wave54-gate.log`).

(Отчёт подготовлен потоком `wave54/w16` (review-cloud2), код не
менялся.)