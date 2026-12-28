# Wave27 review — ветка `wave28/w5`, режим read-only

Дата ревю: 2026-12-28. Область: `121565fa..0d0f1132` (17 коммитов, 56 файлов,
+4402/-770): migrate-пайплайн (G HUB / LGS), слияния `wave27/w1..w9`,
flash `wave27/w6 ui-import-panel` (мерж `9334c1b2`, голова `3c9e0229`),
и разрешение g710-конфликта в мерже `bf3c64c3` (232 конфликт-хунка).

Код не менялся. Проверка — только чтение и прогоны тестов через
`D:\work\gearport\cargo-msvc.cmd`.

## Итог

- CRITICAL: не найдено.
- HIGH: 1 (см. ниже, контрактный пробел в IPC-тестов).

## HIGH-1: новые wire-типы `Migrate*` не покрыты golden-тестами

Мерж-флайш `3c9e0229` («wave27: ui-import-panel») в `crates/openlogi-ipc/src/ipc.rs`:

- поднял `PROTOCOL_VERSION` 47 -> 48 (и обновил пин `protocol_version_is_pinned`,
  тест зелёный);
- добавил `MigrateSource`, `MigrateRequest`, `MigrateResponse` и RPC
  `Agent::run_migrate`.

В `crates/openlogi-ipc/tests/wire_format.rs` (38 тестов, все зелёные) нет ни одного
упоминания `Migrate*` (`grep -i Migrate` пуст). Проволочный сдвиг сделки проходит без
сериализационного золотого якоря: перестановка вариантов `MigrateRequest` или полей
`MigrateResponse` не поймается ни одним тестом. Контракт `ipc` требует якорь на каждый
новый тип с сделки — это девяностый из ФАБРИК файлового контракта, не запрос на срочный
фикс, а реконструкция.

Рекомендация (вне зоны правок этого ревю): добавить сериализационные тесты
`MigrateSource/MigrateRequest/MigrateResponse` в `wire_format.rs` до мержа в `develop`.

## MEDIUM (наблюдения, не блокируют)

1. `3c9e0229` (флайш) вошёл в историю волны первым (мерж `9334c1b2` поверх `121565fa`):
   `PROTOCOL_VERSION` поднят до 48 до вливания остальных веток волны. Тарпк-имена
   стабильны, старый клиент не сломается, но порядок интеграции волн не описан.
2. В `migrate.rs` `execute()` ветка `Apply { sandbox, force }` не валидирует отдельно
   `force`; деструктивный путь закрыт `SandboxPlan` + `--yes`/подтверждением, но в
   отчётах `0.1-release-*.md` это явно не зафиксировано.
3. Отчёты волны (`0.1-release-build-final`, `0.1-gates`, `0.1-security-status`,
   `0.1-g710-cli`) не перекрёстно сверены с фактическим прогоном гейтов; ренер
   `0.1-release-*` не покрывает `build-release.log` (удалён в `gates-status` без
   замещающего артефакта).

## Проверено и чисто

- g710: `LightCommand`/ветки `Light*` в `G710Cmd` отсутствуют (`grep Light` пуст);
  разрешение `bf3c64c3` добавило `--yes`-гейт на каждый write, 16-bit парсинг без
  обрезки (тест `hex16_parsing_keeps_the_full_usage_width`), `status` отвергает
  `--yes`; все тесты (`cargo test -p openlogi-cli g710`) — 15/15.
- `gearport-migrate`: `execute()/build_plan/detect_source` + детект G HUB/LGS,
  `SandboxDir`-гард на пути; `cargo test -p openlogi-agent-core migrate` — 3/3.
- `wire_format.rs`: 38/38 зелёные, включая `protocol_version_is_pinned` (пин = 48) и
  `request_variant_order`.
- `openlogi-agent`: `cargo check -p openlogi-agent --quiet` — 0 ошибок.
- i18n: `rust_i18n::i18n!` объявлен в `openlogi-desktop/src/main.rs`; ключ
  `[import_wizard]` присутствует во всех 24 файлах `crates/openlogi-ui/locales/*.toml`
  (+53 строки на файл в `3c9e0229`).
- Секреты/креденциалы в диффе волны не встречались.

## Команды проверки (воспроизводимо, все через `D:\work\gearport\cargo-msvc.cmd`)

- `test -p openlogi-ipc --test wire_format`
- `test -p openlogi-agent-core migrate`
- `test -p openlogi-cli g710`
- `check -p openlogi-agent --quiet`
- `git log --first-parent 121565fa..0d0f1132` (17 коммитов),
  `git log --merges 121565fa..0d0f1132` (включает `9334c1b2 merge flash: wave27/w6 ui-import-panel`).