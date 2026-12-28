# Волна 15 — ревью (до 06c5acdc)

Дата: 2026-12-28. Зона: коммиты `104eb033`…`06c5acdc` (ветки `wave15/w1`…`w9`),
22 файла, +2849/−173:

| Коммит | Содержание |
|---|---|
| `104eb033`, `7a03bf03` | `camera-audio-enum` — `openlogi-camera/src/inventory.rs` (643 строки): перечисление камер, микрофонов, гарнитур |
| `3250d887` | `cli-migrate-source` — `migrate plan --source ghub\|lgs` |
| `1d5d4bf5` | `usbpcap-to-fixture` — `tools/usbpcap_g710_parse.py --fixture` + тесты |
| `6210a884` | `migrate-roundtrip` — `convert.rs`: детект конфликтов привязок, классы клавиатуры |
| `d45782af` | `review-wave14` — документ |
| `9b1319bc` | `72h-summary-final` — документ |
| `0e2e252a` | `receiver-live` — только документ |
| `701da8b5` | `security-fixes` — `backup`/`sandbox` |

## Итог: критических и высоких находок нет, утечек секретов нет

### Утечки секретов
- Поиск по всему диффу (`api_key|secret|token|passw|credential|BEGIN … PRIVATE`,
  длинные base64-строки, IP-адреса) — совпадения только в тексте документации
  (`72h-*`-отчёты пересказывают существующие защиты: `name_is_secret`,
  `whitelist_discards_key_alias_paths`, плейсхолдер `{SECRET-GUID-VALUE}`).
  Реальных значений нет.
- `inventory.rs` намеренно возвращает `serial`/`unique_id`/`device_path`
  «сырыми» — задокументировано и по контракту относится к `SerialPolicy`
  вызывающей стороны, не к крейту.
- В `tools/ghub_probe.py` и `tools/migrate_plan.py` есть хардкод
  `C:\Users\Greensneak\...` — это файлы вне волны 15; в следующий раз вынести
  в `%LOCALAPPDATA%`-дефолт.

### Что проверено и подтверждено
1. `701da8b5` (security-fixes) — корректно:
   - `backup_ghub_settings` отказывает при существующих файлах в `dest` без
     `--force`; проверка до копирования; тесты покрывают отказ и режим `force`.
   - `ensure_sandbox`: пересечение проверяется в обе стороны (песочница может
     быть и родителем, и потомком конфиг-каталога) по канонизированным путям
     (8.3-формы, `..`, регистр) — обход сравнения закрыт; тесты
     `parent-of-config`, `canonicalizes-dotdot`, `resolve_target_rejects_symlink_escape`.
   - `resolve_target`: симлинк-побег проверяется до записи; пропуск проверки
     для неканонизуемой песочницы задокументирован (нужен юнит-тестам),
     лексические проверки продолжаются.
2. `6210a884` (migrate-roundtrip) — конфликты привязок не молча
   перезаписываются: первое значение остаётся, съёманная карта фиксируется в `notes`
   (тест `verified_binding_conflict_is_reported_not_dropped`); классы
   устройств (`KEYBOARD`) не теряются в `"unknown"`; round-trip
   `to_toml`/`from_toml` покрыт.
3. `104eb033` (camera-audio-enum) — только чтение: MMDevice-перечисление с
   `STGM_READ`, `GetMasterVolumeLevelScalar`, `GetMute`; `unsafe`-блоки явные
   (FFI к COM); `list_*` при отказе источника возвращают пустой список, не
   ошибку.
4. `3250d887` (cli-migrate-source) — `PlanSource` один выбор на команду,
   `--source both` не принимается; коды выхода по контракту §7 (`2` — нет
   источника); диагностика LGS-плана живёт вне плана (контракт §3), ошибки
   в JSON-режиме уходят в stderr.
5. `1d5d4bf5` (usbpcap-to-fixture) — `--fixture` не перезаписывает
   существующий файл без `--force` (код 2), ошибки — код 3; тесты гоняют
   только собственный скрипт через `subprocess`, без сети.

## Находки (не блокирующие)

### M1 (medium) — новый линтовый провал волны 15
`cargo clippy -p gearport-migrate -p openlogi-cli --all-targets -- -D warnings`
падает. Единственная ошибка, введённая волной 15:
- `crates/gearport-migrate/src/convert.rs:155` — `unnecessary_to_owned`
  (`&button.to_string()` в `get`), из `6210a884`; правится одной строкой.

Остальные ~16 ошибок — предсуществующий код волны 6 (`plan.rs`
`too_many_lines` 177/100: функция и до волны 15 имела 188 строк;
`cast_possible_truncation` в `sqlite_ro.rs`) — т.е. гейт и до волны 15 красный,
но `convert.rs:155` регрессия волны 15.

### L1 (low) — формат stderr-диагностики
`plan_lgs_cmd` в `--json`-режиме печатает ошибки через `eprintln` без
единого префикса/формата; парсеру stderr сложнее. Не нарушает контракты,
но стоит согласовать формат диагностики.

### L2 (low) — не-Windows задел в `inventory.rs`
`#[cfg(not(target_os = "windows"))]`-ветки возвращают пустые списки
(микрофоны/гарнитуры на Linux не перечисляются). Задокументировано; на волну 15
не влияет.

## Проверки (локально, `D:\work\gearport\cargo-msvc.cmd`)
- `cargo test -p gearport-migrate` — 94/94 OK
- `cargo test -p openlogi-camera` — 80/80 OK
- `cargo test -p openlogi-cli migrate` — 45/45 OK (233 теста вне фильтра)
- `python tools/tests/test_usbpcap_g710_parse.py` — 52/52 OK
- `cargo clippy -p openlogi-camera --all-targets -- -D warnings` — OK
- `cargo clippy -p gearport-migrate -p openlogi-cli --all-targets -- -D warnings` —
  падает (см. M1: 1 новый + предсуществующие ошибки)

## Вердикт
Волна 15 безопасна по секретам; критических и высоких находок нет.
Security-фиксы `backup`/`sandbox` сделаны правильно и покрыты тестами.
Единственный новый блокер-кандидат — линтовый (`convert.rs:155`), правка
тривиальна, но по условию задачи код не менялся — в очереди следующей волны.

— ревизия: qwen4, 2026-12-28, ветка wave16/w5, без изменений кода.