# Отчёт WP1 (72h-C-w6f): raw-HID и markdown/json-вывод в дифференциальном раннере

Дата: 28.12.2026. Ветка: `wave8/w6`, worktree
`D:\work\gearport-wt\w6`.

Зона: `tools/differential_runner.py`, `tools/tests/test_differential_runner.py`
(новый), этот отчёт. Rust-крейты не тронуты.

## Что сделано

### 1. Поддержка `fixtures/raw-hid/g710-001/records.json`

`differential_runner.py` умел только корпус `fixtures/devices/*`
(`manifest.json` + `profile.json` + `cases/`). Формат raw-HID
(`fixtures/raw-hid/<specimen>/records.json`, schema_version 1:
`specimen`, `source`, `cases[].steps[].{report, payload, expect}` -
второй интерфейс G710+, репорты 3/5/6/8/9) не загружался.

Добавлено:

- `load_raw_records(path)` - загрузка с проверкой схемы:
  `schema_version == 1`, `specimen`, кейсы с `name` и `steps`,
  `report` - положительный int, `payload` - нижний hex, `expect` c `kind`;
  ошибка схемы -> `RunnerError` (код 2);
- `raw_payload_issues(report, payload)` - совещательная проверка
  ширины по `g710-protocol.md` § 4-6: 3 -> 4 байта, 5 (`0x0305`,
  байт репорта включён) -> 7, 6/8 -> 1, 9 -> 12 (маппинг) или 13
  (выкл. зеркалирования); проблемы становятся `issues` записи,
  не фатальны (раскладки - гипотеза до USBPcap-захвата);
- `build_raw_trace(records)` - трасса в том же контракте, что и
  `build_trace` (record: `case`, `idx`, `node`, `report_id`, `match`,
  `req_hex`, `key_hex`, `issues`, `expect`): ключ - точные байты
  без маскировки, `compare_traces` работает как есть, `self-comparison`
  сходится, одно изменённое поле - расходится;
- подкоманда `raw <records.json> [--json] [--markdown] [--out FILE]`;
- проверка `raw-records-load` (19 записей, 4 кейса, репорты 3/5/6/8/9,
  без проблем раскладки) и `raw-records-md-render` в `selftest`.

### 2. Markdown и JSON вывод

- `--markdown` у `trace`, `diff`, `raw`: `render_trace_markdown`
  (# заголовок, маршрут, счётчик, `## Records`-таблица, `## Validation
  issues`) и `render_diff_markdown` - контракт как
  `DiffReport::render_markdown()` в `crates/gearport-qa/src/differential.rs`
  (волна 7/w10): `# Diff: ...`, `- Scope: **SAME-DEVICE|CROSS-DEVICE**`,
  итоги left/right, `- Verdict: **CONVERGED|DIVERGENCE**`, секции
  `## Case` с left-only/right-only и порядковыми расхождениями;
- `--json` у всех команд: структурный вывод (для `raw` - трасса с
  `source_file` и `expect` на каждой записи); `--out` пишет JSON в файл;
- попутно исправлен `projected_key`: кадры без секции аргументов
  (< 5 байт - голый байт LED/backlight в raw-HID) давали IndexError;
  теперь запись без проекции просто пропускается в секции
  `projection_shared` (полнота `only_left`/`only_right` не меняется).

### 3. Тесты `tools/tests/test_differential_runner.py`

27 тестов, 5 классов:

- `TestRawRecordsLoading` - реальная фикстура g710-001 (19 шагов,
  4 кейса, репорты {3,5,6,8,9}); ошибки схемы:нет файла,
  `schema_version=2`, без `specimen`, пустые `cases`, `report` строкой,
  невалидный hex, нет `expect.kind`;
- `TestRawPayloadIssues` - ширины по репортам (3/5/6/8/9) и
  неизвестный репорт;
- `TestRawTrace` - группировка и точные ключи (без маскировки),
  сходство с собой, расходимость при одном изменённом байте;
- `TestMarkdownRendering` - структура `render_trace_markdown`,
  маркер `[\\*]` у записи с problems, `CONVERGED`-дифф без секций
  `## Case`, `CROSS-DEVICE`-дифф с left/right-секциями
  (`g502-x-lightspeed-001` vs `g512-001`);
- `TestCliEndToEnd` - прогон через `subprocess`: `raw --json`
  (19 записей, 4 кейса, `expect`), `raw --markdown`, `raw` по
  умолчанию (`== TRACE`), невыбранный файл -> код 2, `--out` файл,
  `trace/diff --markdown`, `selftest` с `raw-records-load` среди
  `[PASS]` (13 проверок).

## Чем проверено

- `python tools/tests/test_differential_runner.py -v`:
  **27/27 OK**;
- `python tools/differential_runner.py selftest`: все 13 проверок
  `[PASS]` (12 прежних + `raw-records-load`/`raw-records-md-render`);
- `python tools/tests/test_sandbox_apply.py` (22/22 OK) и
  `python tools/tests/test_migrate_plan.py` (17/17 OK) - без
  регрессий;
- прогон на живой фикстурый:
  `raw fixtures/raw-hid/g710-001/records.json` (text, `--markdown`,
  `--json`) - код 0, 19 записей, репорты `0x03/0x05/0x06/0x08/0x09`,
  `match=raw`, без проблем раскладки;
  `diff g502-x-lightspeed-001 g512-001 --markdown` - код 1
  (CROSS-DEVICE/DIVERGENCE по контракту);
- Rust-крейты не менялись, `cargo-msvc.cmd` для этой работы не
  требовался (инструмент - чистый Python 3 stdlib, запускается
  этим же интерпретатором).

## Как откатить

`git revert` коммита `wave8: diff-rawhid`; изменены только
`tools/differential_runner.py`, `tools/tests/test_differential_runner.py`
(новый) и этот отчёт.