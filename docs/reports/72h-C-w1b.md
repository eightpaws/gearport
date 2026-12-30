# WP1 (волна 5, W1) — QA-стенд: g512-001, feature-флаги, property-тесты

Дата: 28.12.2026. Worktree `D:\work\gearport-wt\w1`, ветка `wave5/w1`,
база `767a7cdd` (merge wave4: wave4/w8). Зона: `crates/gearport-qa/**`
(+ автоматические +2 строки в `Cargo.lock`: dev-зависимости `gearport-qa`).

## 1. Состояние на входе

- Волна C.W1 (отчёт `72h-C-w1.md`) создала `crates/gearport-qa`: загрузка
  корпуса, `CassetteReplay`, `replay_cassette`/`replay_fixture`, 6 тестов,
  все на `g502-x-lightspeed-001`.
- Фикстура `fixtures/devices/g512-001` уже в корпусе (7 кассет,
  `report_support = "long_only"`, все обмены `hidpp20`, 46 запросов,
  все 20-байтные `0x11`), проходила только через общий
  `every_repository_specimen_replays`, отдельного покрытия не имела.
- крейт не имел ни фич, ни property-тестов; `proptest 1.12.0` уже присутствовал
  в `Cargo.lock` (зависимость gpui) вместе со всеми транзитивными крейтами
  (`rusty-fork`, `tempfile`, `unarray`, …) — добавление dev-зависимости не
  потребовало сети и новых пакетов.

## 2. Изменения

### 2.1 `crates/gearport-qa/Cargo.toml` — разделение фич

- `gearport-fixture` стал зависим без `fs` по умолчанию:
  `default-features = false`, фича `fs` включается только фичей `corpus`.
- `[features]`: `default = ["corpus"]`; `corpus = ["gearport-fixture/fs"]`.
  Без `corpus` крейт компилируется без файлового ввода-вывода
  (зеркалит философию самого `gearport-fixture`: «Default features perform
  no file I/O»).
- `[dev-dependencies]`: `proptest = "1.12"`, `serde_json.workspace = true`
  (обе версии уже в `Cargo.lock` — инфляция лока +2 строки, см. выше).

### 2.2 `crates/gearport-qa/src/lib.rs` — ядро, g512, property-тесты

- Фича-гейты: `corpus_dir`/`fixture_dir`/`load_fixture`/`corpus_ids`/
  `replay_fixture`/`LoadError`/`workspace_root` и соответствующие тесты
  теперь под `#[cfg(feature = "corpus")]`;реплей-ядро (`CassetteReplay`,
  `ReplayOutcome`, `replay_cassette`) — всегда доступно.
- `replay_cassette` принимает `&HidCassette` вместо `(&Fixture, имя)`:
  чистый контракт без зависимости от `fs`-загрузчика; `replay_fixture`
  (корпус) идёт поверх. Потребителей у крейта в воркспейсе нет
  (`publish = false`, ни один член не зависит), поэтому изменение сигнатуры
  безопасно.
- Тесты g512-001 (корпус):
  - `corpus_contains_the_g512_specimen`,
  - `loads_and_replays_the_g512_fixture` — `manifest().id == g512-001`,
    полный реплей всех 7 кассет,
  - `g512_cassettes_declare_long_only_hidpp20_exchanges` — контракт
   фикстуры: каждый кассет `long_only`, каждый обмен `hidpp20`,
    каждый запрос 20-байтный (`0x11`).
- Корпус-независимые тесты реплея (работают и без `corpus`):
  синтетический кассет `Exact`-обмена — ответ по записи, `NoMatch` на
  чужой запрос, провал `require_complete` при незакрытом `required`,
  self-replay `replay_cassette`.
- Пять property-тестов парсера фикстур, `proptest`, `TestRunner::deterministic()`
  (фиксированный ГСЧ — воспроизводимо, без `cargo-fuzz` и без форков;
  256 кейсов на прогон):
  1. `property_cassette_exchange_hex_roundtrips_through_the_parser` —
     случайные `request`/`response` (0–64 байт) через `format_hex` →
     JSON-документ → `serde_json::from_str::<CassetteExchange>` →
     байт-в-байт равенство.
  2. `property_hex_parser_rejects_noncanonical_reports` — неканоничный hex
     отклоняется: нечётное число цифр, замена символа на гарантированный
     не-hex символ (ASCII), верхний регистр (когда отличается).
  3. `property_hidpp20_key_masks_only_byte3_low_nibble` — ключ `Hidpp20`
     меняет только низкий ниббл `byte[3]` при `len >= 4` и префиксе
     `0x10`/`0x11`; идемпотентен; `Exact` — идентичность. Ключевое
     свойство реплей-корректности: нормализация не выходит за один ниббл.
  4. `property_report_validation_enforces_id_width_rules` — `validate_report`
     по ширине на ID: `0x10`→7 (`ShortOnLongOnly` на `long_only`),
     `0x11`→20, `0x12`→64, чужой ID → `UnsupportedId`, пусто → `Empty`;
     сверяется конкретный класс ошибки.
  5. `property_manifest_roundtrips_and_rejects_unknown_fields` —
     `FixtureManifest` round-trip через JSON + отклонение произвольного
     неизвестного поля (`deny_unknown_fields`).

## 3. Проверка (реальные прогоны)

Все команды из `D:\work\gearport-wt\w1` через `D:\work\gearport\cargo-msvc.cmd`:

- `test -p gearport-qa` — 17/17 зелёные (включая g512 и все 5 property).
- `test -p gearport-qa --no-default-features` — 9/9 зелёные (корпус
  исключён, реплей-ядро и property-тесты работают) — доказательство,
  что разделение фич не фиктивно.
- `clippy -p gearport-qa --all-targets -- -D warnings` — exit 0.
- `clippy -p gearport-qa --all-targets --no-default-features -- -D warnings`
  — exit 0. Единственное предупреждение сборки —
  `workspace.package.description` не используется (корневой `Cargo.toml`,
  существовало до волны, вне зоны).

Промежуточные красные прогоны и их фиксы (для честности): `char::from`
и `*id` в property-тестах (первая компиляция), пропущенное поле `required`
в JSON-документе round-trip теста, `uninlined_format_args` и
`manual_is_ascii_check` в clippy, тесты корпуса без `corpus`-гейта при
`--no-default-features` (12 ошибок компиляции), мёртвые константы
`G502_X`/`G512` без фичи (2 ошибки). Итог — всё вышеперечислено исправлено
и перепроверено.

## 4. Зоны и секреты

- Изменены только `crates/gearport-qa/{Cargo.toml,src/lib.rs}` + `Cargo.lock`
  (автогенерация, +2 строки). Крейты не переименовывались; ветка
  `wave5/w1` не менялась, ничего не пушилось и не мерджилось.
- `grep -rniE 'api[_-]?key|token|password|secret|bearer|ghp_|sk-'` по
  изменённым файлам — совпадений нет.

## 5. Хвосты (вне зоны этой WP)

- `corpus_ids()` глотает ошибку `read_dir` (LOW из `wave3-review.md`) —
  не трогал: файл вне рабочей зоны текущей задачи.
