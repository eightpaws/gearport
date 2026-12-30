# WP5 (72h-E-w4b): `diag legacy` - живой прогон фикстуры и тесты

- Ветка `wave22/w4`, worktree `D:\work\gearport-wt\w4`.
- Инструменты: `D:\work\gearport\cargo-msvc.cmd`
  (build, тесты, clippy, fmt); живой запуск через
  `./target/debug/gearport.exe`.
- Артефакты: `crates/gearport-cli/src/cmd/diag/legacy.rs`
  (7 новых тестов), этот отчёт.
- Основание: WP5 плана 72h-E; реальное железо не
  использовалось, команда читает только JSON-фикстуру.
- Дата: 28.12.2026.

## 1. Что сделано

1. Собран бинарь: `cargo-msvc.cmd build -p gearport-cli
   --bin gearport` - `Finished dev profile ... in 17.40s`.
2. Живой прогон (read-only, без устройства):
   `gearport diag legacy --fixture fixtures/raw-hid/g710-001/records.json`
   - `fixture: fixtures/raw-hid/g710-001/records.json`,
     `schema_version: 1`, `specimen: g710-001`;
   - 4 кейса: `m1-m3` (5/5), `g-keys` (8/8), `backlight`
     (4/4), `game-mode` (2/2);
   - все 19 шагов декодированы и совпали с `expect.kind`;
   - итог: `summary: 19 steps, all decoded and matched`,
     код возврата 0.
3. В `crates/gearport-cli/src/cmd/diag/legacy.rs` добавлены
   7 тестов (итого 19 в модуле, включая 12 прежних):
   - `run_accepts_the_repository_fixture` - полный путь
     команды (чтение, декод, вывод, код возврата) на
     репозиторной фикстуре;
   - `empty_specimen_is_an_error` - фикстура без `specimen`
     отклоняется;
   - `empty_case_name_is_an_error` - кейс без имени
     отклоняется;
   - `invalid_hex_bytes_are_reported_per_step` - не-hex
     байты в payload дают `DecodeFailed` на уровне шага;
   - `extra_expect_fields_beyond_kind_are_not_checked_here`
     - фиксирует контракт: сравнивается только `expect.kind`,
     доп. поля (`index` и т.п.) не проверяются (полный
     контракт - в `gearport-qa`);
   - `decoded_descriptions_match_the_reviewed_types` -
     золотые описания всех типов записей (M1/M2/M3,
     M-R, G1, LEDs, backlight, gkey-mapping,
     mirror-disabled, game-mode on/off);
   - `run_counts_failures_against_the_whole_fixture` -
     сообщение ошибки считает отказы относительно всего
     фикстара: `1 of 2 recorded steps failed`.

## 2. Чем проверено

- `cargo-msvc.cmd test -p gearport-cli` - 318 passed,
  0 failed (до правок - 311; +7 новых).
- Фокус: `cargo-msvc.cmd test -p gearport-cli diag::legacy`
  - 19/19.
- При написании золотых описаний живой прогон выявил
  расхождение: payload `30` (report 6) декодируется в
  `LEDs 0x03`, а не `LEDs 0x30` (битовая маска, не байт);
  ожидание теста исправлено на живое значение.
- `clippy -p gearport-cli --all-targets -- -D warnings`:
  `gearport-cli` - сам без предупреждений; падение даёт
  зависимость `gearport-migrate` (11 ошибок: `convert.rs`,
  `plan.rs`, `sqlite_ro.rs`) - dívida существующая, файлы
  вне зоны этой волны, не тронуты.
- `fmt -p gearport-cli -- --check`: расхождения только в
  `cmd/receiver.rs` (11 гунков, существующие);
  `diag/legacy.rs` чист.
- Железо не использовалось: `diag legacy` - чистый
  файловый decode-путь (`opens_devices_directly() == false`
  для `Legacy` в `diag.rs`).

## 3. Откат

`git revert` коммита `wave22: diag-legacy-live`: затрагивает
`crates/gearport-cli/src/cmd/diag/legacy.rs` и
`docs/reports/72h-E-w4b.md`. Прежняя версия этого отчёта
(волна 10, `g710-write-plan`) сохранена в истории
(коммит `00da9911`).

## 4. Открытые точки

- Клип-диат `gearport-migrate` под `-D warnings`: 11
  предупреждений в `convert.rs`/`plan.rs`/`sqlite_ro.rs` -
  вне зоны волны, требует отдельной задачи.
- `fmt -p gearport-cli`: 11 гунков в `cmd/receiver.rs` -
  вне зоны волны.
- Золотые описания (`decoded_descriptions_match_the_reviewed_types`)
  привязаны к текущему выводу `gearport-legacy`; при изменении
  `describe()` тест намеренно падает - это точка сверки.