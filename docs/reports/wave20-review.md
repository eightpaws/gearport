# Ревью волны 20 (wave21/w5, `D:\work\gearport-wt\w5`)

Дата: 28.12.2026. База: `f05adf59` (merge wave20: wave20/w9), ветка `wave21/w5` =
`develop` по содержимому (`develop..HEAD` пуст). Код не менялся, ветка не
трогалась, не пушилась.

Область ревью (волна 20): `0def98f7` (flash: `219664ec` wave18/w19-ревью) →
`f05adf59`. Коммиты: `219664ec` reviews-wave18-19, `3f0e5e66` next-steps,
`fbaebf9a` demo-review, `52f40634` guard-crate, `a634fe13` 72h-итог,
`49a440a5` camera-review, `c0de5825` cli-diag-legacy, мержи `3b9af0f0`…
`f05adf59` (каждый мерж линейно вносил ровно один коммит волны).

Код волны 20: `crates/gearport-guard` (новый крейт, 7 файлов),
`crates/gearport-cli/src/cmd/diag/legacy.rs` + `diag.rs`,
`crates/gearport-camera/src/inventory.rs` + регресс-тест.

## Вердикт

Critical: не найдено.

High:

1. **fmt-гейт красный и ухудшён новой волной.** `cargo-msvc.cmd fmt --all --
   --check` на HEAD даёт 112 диф-блоков (в `72h-итог` зафиксировано 98 на
   волне 19). 13 блоковых - из новых файлов `gearport-guard` (`apply.rs` 5,
   `backend.rs` 2, `journal.rs`/`lib.rs`/`policy.rs` по 1, остальные 4).
   Отчёт `72h-C-w2g` проверил только тесты и clippy; fmt-гейт волна 20 не
   гоняла, хотя он был зафиксирован красным в `72h-итог` §5 и
   `wave18-review` HIGH-1. Новый крейт усугубил известный красный гейт.

2. **clippy-гейт красный: `gearport-migrate`.** `clippy -p gearport-migrate
   -- -D warnings` - 11 ошибок (в `72h-итог` на волне 19 было 28; борг
   волн 11-16, крейт не менялся с `c4b7bc69`). Это не вклад волны 20, но
   гейт блокирует всю зависимую ветку: `gearport-cli` тянет `gearport-migrate`,
   поэтому `clippy -p gearport-cli --all-targets -D warnings` на HEAD
   не проходит (проверено - падает компиляция `gearport-migrate`).

## Medium

3. **`gearport-guard`: частичный журнал теряется при ошибке.**
   `apply::apply_policy` дописывает `JournalEntry` до `backend.set`, при
   ошибке возвращает `Err(ApplyError)`, и уже записанные бэкенду изменения
   нельзя откатить - вызывающий сторона не получает ни журнала, ни списка
   записанного. Дописывающий комментарий («наберётся только тот журнал, что
   записан до сбоя - это честно») не выполним: `Err` не несёт журнал.
   Предложение: на ошибке возвращать `Result<RollbackJournal, (E, RollbackJournal)>`
   либо вкладывать журнал в `ApplyError`. Пока реальный бэкенд не подключён
   (`MemoryBackend` - тестовый), рантайм-ущерба нет - это дефект контракта
   для будущего реестрового бэкенда.

4. **`gearport-guard`: содержимое `deny_device_ids` не попадает в политику.**
   `default_policy` валидирует список и затем пишет фиксированный
   `DenyDeviceIDs = DWORD 1`; сами HWID никуда не кодируются (закреплено
   тестом `default_policy_covers_three_channels`: «все целевые значения 1»).
   Бэкенд, честно исполняющий `PolicyValue`, не сможет запретить конкретные
   устройства. До реального бэкенда - проектный дефект формы данных, а не
   рантайм-баг.

5. **`72h-C-w2g`: отчёт неполон по гейтам.** Заявлены «10/10 тестов,
   clippy чист» (я проверил - верно), но не заявлен статус fmt-гейта,
   которого крейт сам добавил 13 блоков (см. High-1).

## Low

6. `c0de5825` (cli-diag-legacy) несёт вместе с кодом чужой старый отчёт
   `docs/reports/72h-E-w4.md` (USBPcap, волна 9/w4) - гигиена коммита.
7. `legacy.rs`: опечатка «underling error» (→ underlying),
   приватные поля `StepLine.case_name/number` - только для внутреннего
   использования, не публичный API.
8. Отчёты `wave18/w19-review`, `72h-итог`, `demo-review`, `next-steps`
   внутренне непротиворечивы; выборочные проверки (тесты, fmt, clippy)
   подтвердили их заявления о красных гейтах.

## Проверено (только `D:\work\gearport\cargo-msvc.cmd`, внутри worktree)

- `test -p gearport-guard` - 10/10 зелёные (заявленное в `72h-C-w2g`
  подтверждено).
- `test -p gearport-cli` - все тесты зелёные (включая 12 тестов `legacy`).
- `test -p gearport-camera` - 81/81 зелёные, включая
  `audio_enumeration_survives_a_bare_thread` (регресс COM-апартаментов).
- `clippy -p gearport-guard -p gearport-camera --all-targets -D warnings` -
  чисто (единственное предупреждение `workspace.package.description` -
  предсуществующее, вне зоны).
- `clippy -p gearport-migrate -- -D warnings` - 11 ошибок (см. High-2).
- `check --workspace` - успех (только предупреждения `unused_dependencies`
  в `gearport-ui` и `workspace.package.description`).
- Живой прогон `gearport diag legacy --fixture
  fixtures/raw-hid/g710-001/records.json` - команда работает, 19 step-строк
  декодируются без ошибки.
- `fmt --all -- --check` - 112 блоков, из них 13 в `gearport-guard`.

Итог: волна 20 по своей зоне кода корректна (тесты, clippy новых крейтов
зелёные), но вскрывает два красных гейта, усугублённых самой волной
(fmt +13), и два контрактных дефекта `gearport-guard` (частичный журнал,
некодирование HWID-списка), которые надо закрыть до подключения реального
реестрового бэкенда.