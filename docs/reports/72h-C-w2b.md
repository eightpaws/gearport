# 72h-C · WP1: G710+ raw-HID реплей-стенд в `gearport-qa`

Дата: 28.12.2026 · Ветка: `wave9/w2` (worktree `D:\work\gearport-wt\w2`, база `69b52821`)

## Что сделано

Интеграционный тест `crates/gearport-qa/tests/g710_replay.rs`: загрузка
`fixtures/raw-hid/g710-001/records.json` и реплей всех 19 шагов через
декодеры `gearport-legacy` (`decode_record` + `decode_report`), плюс
проверка ошибок на битых данных.

### Сборка

- `crates/gearport-qa/Cargo.toml`: `gearport-legacy` в `dev-dependencies`
  (QA-крейт не содержит логики декодирования своей; тест потребляет
  продакшн-декодеры). `Cargo.lock` обновлён соответствующей записью.

### Тест `replays_every_recorded_step`

- Загружает фикстуру (`serde_json`), проверяет `specimen == "g710-001"` и
  `schema_version == 1`.
- Проверяет набор кейсов: `m1-m3`, `g-keys`, `backlight`, `game-mode`
  (порядок и состав).
- Для каждого шага: `gearport_legacy::decode_record(report, payload)` и
  сверка с `expect`-блоком фикстуры по всем видам: `m-key`, `g-key`,
  `record-start`, `leds` (nibble), `backlight`, `gkey-mapping` (порядок
  ключей 1..6 и usage-коды), `mirror-disabled`, `game-mode` (on/off).
- Каждый шаг дополнительно прогоняется через `decode_report` (конверт =
  id + payload) — конверт и payload-декодер обязаны согласиться.
- Итог: 19 шагов, 0 пропущено.

### Тест `corrupt_reports_are_rejected`

Матрица битых данных (13 кейсов) с ожиданием точной ошибки:

- report 3: короткий (3 байта) и длинный (5 байт) payload ->
  `BadLength`; коды 0x00, 0x07, 0x14 (гэпы в диапазонах G/M/record)
  -> `UnknownCode { context: "report 3 event" }`.
- report 5 (0x0305): короткий фрейм (6 байт) -> `BadLength`;
 битый префикс (0x06 вместо 0x05) -> `UnknownCode { context: "game mode prefix" }`;
 битый суффикс (0x48 вместо 0x49) -> `UnknownCode { context: "game mode frame" }`.
- feature 6/8/9: пустой payload -> `BadLength` (ожидания 1/1/2);
  нечётный mapping-payload -> `BadLength`.
- неизвестный id 0x42 -> `UnknownCode { context: "G710 report id" }`.
- пустой конверт (`decode_report(&[])`) -> `BadLength`.

## Чем проверено

Все прогоны через `D:\work\gearport\cargo-msvc.cmd` (MSVC, rust 1.101):

- `cargo test -p gearport-qa`: **37/37 зелёные** (35 юнит-теста крейта +
  2 интеграционных: `replays_every_recorded_step`,
  `corrupt_reports_are_rejected`).
- `cargo clippy -p gearport-qa --all-targets -- -D warnings`: чисто
  (включая `too_many_lines` — таблица мутаций вынесена на уровень файла
  без подавления линтов).
- `cargo fmt -p gearport-qa -- --check`: чисто.

Предупреждение `unused field description in workspace.package` —
предсуществующее, вне зоны задачи, не трогал.

## Границы

Зона `crates/gearport-qa/**` при соблюдении: изменены `Cargo.toml`
крейта (dev-зависимость) и `Cargo.lock` (её мандатная запись), добавлен
`tests/g710_replay.rs`. Фикстура `fixtures/raw-hid/g710-001/records.json`
— read-only, не менялась. `gearport-legacy` не тронут.