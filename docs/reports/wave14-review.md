# Ревью волны 14: до `ad9b0ff2` (включительно)

Дата: 2026-12-28. Worktree: `D:\work\gearport-wt\w5`, ветка `wave15/w5`.
База: `ff7b436f`; предмет: 8 topic-коммитов до `ad9b0ff2` (merge wave14:
wave14/w10). Дифф волны: 20 файлов, +2706 / −137.

## 1. Состав волны (порядок в истории)

| Коммит | Задача |
|---|---|
| `85dc9cb6` | g710-session-proto: снапшот/откат `G710Session` + `SimulatedDevice::snapshot` |
| `3ebec2be` | migrate-lgs-plan: `gearport-migrate/src/lgs_plan.rs` (1228, +8 тестов) + `quick-xml` |
| `8b758b58` | 72h-итог: сводка волны (`72h-итог.md`, +221/−90) |
| `b94b2d96` | review-wave13 (документ) |
| `a2260ad8` | g710-spec-fixes: `g710-hidpp10-ids.md`, `g710-protocol.md`, `g710-write-plan.md` (+ отчёт `72h-E-w8.md`) |
| `db8068ba` | vendor-autoinstall-spec: `docs/specs/vendor-autoinstall-block.md` (215) |
| `1142d353` | security-audit: `docs/reports/security-audit.md` (147) |
| `b5c49435` | qa-all-fixtures: `gearport-qa/tests/fixture_manifests.rs` (79, +3 теста) |

Мержи: `4d4d0382 → 8e0d84ea → 934d2f99 → 071559bc → d73df554 → a686c7df →
6e68ade0 → ad9b0ff2` — все родители — topic-коммиты волны либо предыдущий
merge, без сюрпризов.

## 2. Вердикт

- Critical: 0. High: 0.
- Утечки секретов: нет. Дифф `ff7b436f..ad9b0ff2` просканирован по
  ключевым словам (password, secret, token, api key, `BEGIN … PRIVATE`,
  AKIA, ghp_, github_pat, sk-…, Bearer, ssh-rsa, AES): основание — только
  защитные механизмы (`secrets::name_is_secret`, белый список ключей
  `Cockpit66.0/…/whitelist`, плейсхолдер `{SECRET-GUID-VALUE}` в тесте
  `whitelist_discards_key_alias_paths`) и упоминание `AuthToken` как
  защищаемого свойства в черновике аудита. Реальных ключей, токенов или
  приватных адресов в диффе нет.

## 3. Проверки (только `D:\work\gearport\cargo-msvc.cmd`, 28.12.2026)

| Команда | Результат |
|---|---|
| `test -p gearport-migrate` | 88/88, 0 failed (80 → 88: +8 тестов `lgs_plan`) |
| `test -p gearport-legacy --lib` | 68/68, 0 failed (в общем прогоне зелёны также реплей-тесты) |
| `test -p gearport-qa --test fixture_manifests` | 3/3, 0 failed; `g710_replay` 2/2 |
| `clippy -p gearport-migrate --all-targets -- -D warnings` | Красный: 10 предупреждений в lib + 6 в lib-test — все в `plan.rs` и `sqlite_ro.rs` (долг волны 11/13); `lgs_plan.rs` — 0 |
| `clippy -p gearport-legacy --all-targets -- -D warnings` | Зелёный (единственное предупреждение — `description` в `[workspace.package]`, унаследовано от upstream `fe60c43f`) |
| `clippy -p gearport-qa --all-targets -- -D warnings` | Красный: 3 ошибки `tests_outside_test_module` в новом `fixture_manifests.rs` (см. 4.1) |
| `fmt --all -- --check` | Красный (см. 4.2) |

CI-гейты, под которые это писано (`.github/workflows/ci.yml`):
`fmt` — `cargo fmt --all -- --check`; `clippy` —
`cargo clippy --workspace --all-targets -- -D warnings`.

## 4. Находки

### 4.1 (Medium) `fixture_manifests.rs` ломает CI-гейт clippy — один атрибут

Новый `crates/gearport-qa/tests/fixture_manifests.rs` (коммит `b5c49435`)
объявляет три `#[test]`-функции (:17, :27, :67) вне `#[cfg(test)]`-модуля
и без `#![expect(clippy::tests_outside_test_module, …)]`. Сестринский
файл `g710_replay.rs:11-17` в этом же крейте уже несёт ровно такой
атрибут с обоснованием («Integration tests…». «…own test-only crate»).
С `-- -D warnings` (гейт CI) это 3 ошибки → джоба `clippy` красная.
Воспроизведено локально; причина новая — файла на базе `ff7b436f` не было.
Фикс — одна строка: скопировать `expect`-атрибут из `g710_replay.rs`.

### 4.2 (Low) `fmt` — красный, и файлы волны в нём есть

`cargo fmt --all -- --check` в этом дереве даёт диффы в ~30 файлах,
включая файлы самой волны 14: `lgs_plan.rs` (16) и
`fixture_manifests.rs` (7). Также красный в файлах, которых волна не
 трогала (`wal.rs` — волна 6, `gearport-cli`, `gearport-desktop`,
`gearport-agent/src/autostart/windows.rs`); по `72h-итог.md` это
задокументированный долг (61 «Diff in» на хеде волны 13). Без CI-логов
нельзя различить «гейт уже красный на мастере» и «локальный rustfmt >=
CI-шного», но файлы волны красны в любом случае: перед PR нужен
`cargo fmt` хотя бы по изменённым файлам (`lgs_plan.rs`,
`fixture_manifests.rs`, `session.rs`, `writer.rs`).

### 4.3 (Medium) `DeviceSnapshot` не экспортируется, хотя его возвращает публичный метод

`SimulatedDevice::snapshot()` (`crates/gearport-legacy/src/writer.rs:435`) —
`pub fn`, возвращает `DeviceSnapshot`; модуль `writer` приватный
(`lib.rs:41`), а `pub use writer::{…}` (`lib.rs:58-60`) содержит
`Frame, PlannedStep, SimulatedDevice, StepOutcome, StepVerdict, WriteError,
WriteIntent, WritePlan` — `DeviceSnapshot` нет. Внешний код может вызвать
метод, но не может назвать тип в своей сигнатуре; для `G710Snapshot`
(экспортирован, `lib.rs:57`) поле `device: DeviceSnapshot` тоже остаётся
безымянным. Фикс — `pub use writer::DeviceSnapshot`.

### 4.4 (Low) Механизм 4.1 волны 13 закрыт, но названный там регрессионный тест отсутствует

`G710Session::apply` теперь берёт снапшот до первого кадра
(`session.rs:210` `snapshot`, `:220` `restore`) и откатывается по
ошибке; тесты `a_mismatched_readback_rolls_the_session_back` (`:514`) и
`a_failed_run_restores_the_device_to_its_snapshot` (`:546`) это
покрывают в части устройства. Но оба теста идут через `Remap` (ранг 0),
который падает первым: залипание/откат `BacklightCache` (мутируется в
`run()` до верификации) не оттестировано. Сценарий из рекомендации
волны 13 (`[Backlight, заведомо не-сводящийся GameMode]`, затем
`!cache().set_seen()`) нужен прямо сейчас — он ловит единственный
остаточный путь рассогласования.

### 4.5 (Low) `lgs_plan` не подключён ни к одному потребителю

`plan_lgs` экспортирован (`lib.rs:44`, `:50-53`), но вызывающего кода
нет: `Command::Plan` бина `gearport-migrate` (`src/main.rs:50`,
`:109`) берёт только `--db`/`--json` (G HUB), мостов через `lgs_plan`
нет. Для waves-этапа «готово к подключению» это нормально, но до
волны подключения функция недоступна пользователю.

### 4.6 (Low) Русский текст в англоязычном `gearport-legacy`

`writer.rs:355-356` и `:432-433` — единственные кириллические строки
крейта (и по всему `gearport-legacy`): в doc-комментариих модуля и в
комментарии `snapshot()`, причём внутри одного предложения смешаны
два языка («… Rollback = перезапись …»). Фикс — перевести в английский,
как в остальном крейте.

### 4.7 (Информационно) Спеки и аудит волны 14 — проверяемые, я проверил

- `vendor-autoinstall-block.md`: `LOGITECH_VENDOR_ID` —
  `gearport-device-registry/src/lib.rs:22` ✓; `DeviceRoute` —
  `gearport-core/src/hid/route.rs:42` ✓; автозапуск HKCU Run —
  `gearport-agent/src/autostart/windows.rs:11-13` ✓;
  `slots.rs`/`receiver.rs` существуют ✓.
- `g710-spec-fixes` (`a2260ad8`): исправления (`RegionMixin0`/`M3000`-списки,
  удаление «six special codes» из `g710-write-plan`/`g710-gkeys`)
  снабжены источниками (артефакты LGS, таблицы W1); новых фактов без
  источника не было замечено.
- `security-audit.md`: находки 4.x (sandbox-ses, симлинк-хэш,
  префикс существующего хеша) — не волна 14, а документация старого долга;
  отчёт не вводит новых рисков.

## 5. Плюсы волны (контекст)

- `g710-session-proto`: 4.1 волны 13 закрыт на уровне механизма;
  публичное API `snapshot/restore/apply`; 68/68 тестов `--lib` зелёные.
- `migrate-lgs-plan`: `lgs_plan.rs` — clippy-чистый (0 предупреждений
  из 16 в крейте), read-only, с `secrets::name_is_secret`-стражами
  (`lgs_plan.rs:31`, `:321`, `:364`) и тестом-защитником
  (`:1208`); `quick-xml` без опасных фич, версия согласована с
  `Cargo.lock`.
- `72h-итог.md`: честно документирует fmt/clippy-долг; мои прогоны
  сходятся с документированным «10 + 6 = 16» в `gearport-migrate`.
- `qa-all-fixtures`: +3 теста каталога/реплея и отказов, все зелёные.

## 6. Что дальше (для волны 15)

1. `#![expect(clippy::tests_outside_test_module, reason = …)]` в
   `fixture_manifests.rs` — иначе `clippy`-гейт красен (причина новая).
2. `pub use writer::DeviceSnapshot` в `gearport-legacy`.
3. `cargo fmt` по файлам волны + решение по общему красному `fmt`
   (проверить джоб в CI, чтобы отделить дрейф тулчейна от долга).
4. Регресс-тест 4.4: `[Backlight, заведомо не-сводящийся шаг]` →
   ошибка → `!session.cache().set_seen()`.
5. Подключить `plan_lgs` к CLI (если не запланировано отдельно).

Проверка ревью: `git diff ff7b436f ad9b0ff2` прочитан целиком; тесты и
проверки — только через `D:\work\gearport\cargo-msvc.cmd` (28.12.2026);
рабочее дерево `w5` чистое, код волны не менялся.