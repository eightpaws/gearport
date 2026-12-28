# HIGH-находки: статус против факта (wave17..wave21 + privacy/security/acceptance)

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w7`, ветка `wave23/w7`,
HEAD `2c41568d` (merge wave22: wave22/w9). Код не менялся; артефакт -
только этот отчёт. Сборка/тесты/гейты - только через
`D:\work\gearport\cargo-msvc.cmd`, прогоны свежие, 28.12.2026.

Источники находок: `wave17-review.md`, `wave18-review.md`,
`wave19-review.md`, `wave20-review.md`, `wave21-review.md`,
`privacy-readonly-review.md`, `privacy-audit-final.md`,
`security-audit.md`, `acceptance.md` (§4).

Сводка: 6 уникальных HIGH. Закрыто: 4 (полностью) + 1 частично
(гейты), 1 открытый (fmt-долг вне зоны волн 17-18).

## 1. GUI `openlogi-desktop.exe` - stack overflow при прямом запуске

Источник: `wave18-review.md` HIGH-2 (находка `72h-H-w1.md`, волна 18);
повторено в `acceptance.md` §4.1 и `72h-J-w6.md` §5.1.

**Статус: ЗАКРЫТО.**

- Причина найдена и исправлена в `528f636c` (merge `f7e08293`
  `wave22: gui-stack-overflow`): `crates/openlogi-desktop/build.rs:40`
  - линкерный аргумент `/STACK:8388608` (8 МиБ) для Windows-таргетов.
  Файл присутствует на хеде (проверено чтением).
- Диагностика и фикс задокументированы: `docs/reports/72h-H-w1e.md`
  (причина - инициализация `SimpleBackend` i18n, ~23 000 вставок в
  одной функции > резерв 1 МиБ стека MSVC); регресс-скрипт
  `crates/openlogi-desktop/scripts/smoke-launch.py` (PASS, 6 c без
  падения; до фикса `0xC00000FD`).
- В `acceptance.md` §6.5 остаётся ручной пункт «прогнать сценарий
  повторного» - механика закрыта, повторный прогон - ручной шаг.

## 2. `lgs_plan` неприменим: 6 одинаковых целей `profile.json#game-applets`

Источник: `wave19-review.md` HIGH-3 (находка 1 `72h-H-w4.md`;
`72h-J-w6.md` §5.2-5.3 - e2e прошёл только по демо-плану из-за дефекта).

**Статус: ЗАКРЫТО.**

- Фикс `9fee639c` (`wave21: lgs-plan-fix`): уникальные цели
  `.../game-applets/{tag}`, `dpi/{model}/{mode}`, новая диагностика
  дублей (`wave21-review.md` §Что закрыто).
- Регресс на хеде: `crates/gearport-migrate/src/lgs_plan.rs:1402`
  `real_lgs_shape_has_unique_targets_and_applies` - свежий прогон
  `cargo-msvc.cmd test -p gearport-migrate --lib
  real_lgs_shape_has_unique_targets_and_applies` - 1 passed, 0 failed.
- `2ceb6043` (`wave22: e2e-real-lgs`): полный `scripts/e2e-migrate.cmd`
  RC=0 на **реальном** LGS-каталоге - план 122 записей применён
  (`ok: true`, `checked: 122`, `mismatches: []`), двойник
  `verify`/`rollback` зелёные, источник не изменён
  (`72h-H-w2b.md`, `e2e-migrate.log`). Оговорка оттуда же: прогон
  ручной (`acceptance.md` §6.6).

## 3. E2E-лог и E2E-цикл сняты до коммитов волны (демо-план вместо реального)

Источник: `wave19-review.md` HIGH-2 (лог на базе волны) и его
следствие - `72h-H-w4.md` находка 3 (верификация через Python-двойник,
реальный LGS не подтверждён).

**Статус: ЗАКРЫТО (в части доказательной базы на хеде).**

- `2ceb6043` (`wave22: e2e-real-lgs`) перезапустил e2e на хеде:
  реальный LGS-план, 122 записи, `apply` не отклоняет (код 2 закрыт);
  `e2e-migrate.log` и `72h-H-w2b.md` све на коммите `2ceb6043`.
- Оговорка, не закрывается этим отчётом: верификация/откат в CLI не
  реализованы - `verify`/`rollback` по-прежнему идут через
  `tools/sandbox_apply.py` (контрактный двойник); это зафиксировано
  в `acceptance.md` §5 и остаётся ограничениям поставки, а не находкой
  e2e-лога.

## 4. Красный `fmt`-гейт, усугублённый волнами 17-18

Источник: `wave17-review.md` HIGH-1 (93 блока, +23 в `lgs_plan.rs`/
`receiver.rs`), `wave18-review.md` HIGH-1 (`receiver.rs` 6 -> 10).

**Статус: ЧАСТИЧНО ЗАКРЫТО.**

- Зона волн 17-18 чиста: `bbedf57b` (`wave22: cli-fmt-clippy`)
  отформатировал `receiver.rs`, `lgs_plan.rs`, `sandbox.rs`,
  `plan.rs`, `sqlite_ro.rs`, `wal.rs`, `convert.rs`,
  `rollback_manifest.rs`, `main.rs` (`72h-D-w3b.md`).
- Свежий прогон `fmt --all -- --check` на `2c41568d` - по-прежнему
  EXIT 1, но **22 блока** вместо 111 (`acceptance.md` §3):
  `gearport-guard` 9, `gearport-qa` 7 (`fixture_manifests.rs`),
  `gearport-legacy` 3, `openlogi-core` 1, `openlogi-desktop` 2.
  Все 22 - вне зоны волн 17-18 (борг `gearport-guard` - волна 20,
  `gearport-qa`/`gearport-legacy` - более ранние); сам гейт красный.

## 5. Красный `clippy`-гейт: `gearport-migrate` (28 -> 11 -> 17 ошибок)

Источник: `wave17-review.md` HIGH-2, `wave20-review.md` High-2,
`wave21-review.md` §Новые находки 1; `acceptance.md` §4.2.

**Статус: ЧАСТИЧНО ЗАКРЫТО (заявленная зона закрыта, гейт красный).**

- `bbedf57b` (`wave22: cli-fmt-clippy`) исправил 18 diagnostics в
  `gearport-migrate` (`convert.rs`, `plan.rs`, `sqlite_ro.rs`,
  `main.rs`); `72h-D-w3b.md`: `clippy -p gearport-migrate --all-targets
  -- -D warnings` чист, тесты 103 + 311 зелёные.
- Свежий прогон на `2c41568d`:
  `clippy -p gearport-migrate --all-targets -- -D warnings` - **EXIT 0**
  (подтверждено).
  `clippy -p gearport-migrate -p openlogi-cli -p openlogi-device
  --all-targets -- -D warnings` - EXIT 101: 3 ошибки, все в
  `openlogi-cli/src/cmd/devices.rs:154,161,168` (`expect_used`) -
  остаток `72h-D-w3b.md` §3, вне зоны волны; гейт-блок.

## 6. `acceptance.md` - недостоверные числа гейтов

Источник: `wave19-review.md` HIGH-1 (98 блоков записано, факт 87;
внутренняя арифметика противоречива).

**Статус: ЗАКРЫТО.**

- `7f67fdcc` (`wave21: acceptance-honest`) переписал `acceptance.md`:
  красные гейты задокументированы как факт с раскладкой
  (`wave21-review.md` §Что закрыто).
- Текущий `acceptance.md` (обновлён `fbdb2d13`, HEAD `9b69985a`) даёт
  раскладку 111 блоков по крейтам, что сходится с прогонами волн 20-21;
  на хеде `2c41568d` после `bbedf57b` - 22 блока (см. §4), раскладка
  в файле уже неактуальна как «текущая», но недостоверность арифметики
  (98/11 в `receiver.rs` при «+5») больше не воспроизводится.

## Отчёты без HIGH-находок (для полноты)

- `privacy-readonly-review.md` (волна 17): «Критических или серьёзных
  утечек данных нет»; зафиксированы 3 открытых риска §6 - все
  нижи порога (маскировка на стороне потребителя - by design).
- `privacy-audit-final.md` (волна 22): «HIGH-находок нет»; 4 MEDIUM
  (маскировка `receiver slots`/`camera get`, `convert --force` без
  пре-копии, `diag dpi` без восстановления на путях ошибки) -
  закрытию по данному отчёту не подлежат, отдельная задача.
- `security-audit.md` (волна 14): «Критических утечек... не найдено»,
  все находки MEDIUM и ниже.
- `wave21-review.md`: «критических и новых высокорисковых находок
  нет»; перечисляет только пред-существующий долг (см. §4-§5) и
  косметические заметки (`ReceiverSimulator` без живой сверки,
  `Clone` на `ReceiverRequest`, `%LOG%.tmp`).
- `acceptance.md` §4 (на хеде волны 22): 2 открытых HIGH -
  GUI stack overflow (закрыт, §1) и fmt/clippy (частично, §4-§5);
  `list` печатает серийник открыто - в `acceptance.md` §5 как строка
  «Известные», в волну 17-21 не классифицировался как HIGH,
  в текущем отчёте вне охвата.

## Вердикт

Из 6 уникальных HIGH волн 17-21 закрыто 4 полностью (GUI
stack overflow, `lgs_plan`, e2e-доказательства на хеде, арифметика
`acceptance.md`), 2 - частично: `fmt` и `clippy` чисты в зоне волн
17-18 (`lgs_plan.rs`, `receiver.rs`, `gearport-migrate` - подтверждено
свежими прогонами на `2c41568d`), но оба гейта на всём workspace
красны из-за долга вне зоны этих волн (fmt: `gearport-guard`/`qa`/
`legacy` - 22 блока; clippy: `openlogi-cli/src/cmd/devices.rs` -
3 ошибки). Закрытие остатка - отдельная волна, не текущая задача.

## Откат

`git rm docs/reports/high-findings-status.md` - файл единственный
артефакт, код не менялся.