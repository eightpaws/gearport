# 72h-D-w4f: WP7 - convert(plan) -> Gearport config (TOML) в gearport-migrate

Дата: 28.12.2026. Ветка: `wave12/w4`, worktree `D:\work\gearport-wt\w4`.

## Что сделано

1. `crates/gearport-migrate/src/convert.rs` (новый модуль, ~350 строк с тестами):
   - `convert(&MigrationPlan) -> Result<ConvertedConfig, ConvertError>` -
     конвертация плана G HUB (из `plan::plan`) в черновик конфига Gearport:
     - устройства из `plan.devices` - ключ `devices` = нормализованный
       `modelId` (`device_slug`: нижний регистр, `_`/` ` -> `-`, только
       `[a-z0-9-]`), `model_id` и `kind` дословно из плана;
     - привязки только из `verified`-назначений с целью `ButtonId::…`
       (имена `G6`..`G9`); `inferred`/`unmapped`/`unparsed`/`settings`
       привязкой не становятся, а попадают в `unmapped_assignments`
       (из плана) и `notes`;
     - `schema_version = 11` (`CONVERT_SCHEMA_VERSION`) - зеркало
       `openlogi_core::config::SCHEMA_VERSION`;
     - `ConvertError::PlanNotBuilt` при `plan.ok == false` - ошибки плана
       перечисляются, конвертация не выполняется.
   - формат - **TOML** (`toml` 0.8 из workspace-зависимостей), как у
     `'crates/openlogi-core/src/config.rs`: sippy не вводится, JSON не
     используется; `ConvertedConfig::{to_toml, from_toml}` - сериализация
     и round-trip; порядок полей в структуре подобран под TOML (скаляры
     и массивы до таблиц), `bindings` внутри устройства - вложенная
     таблица `[devices.<slug>.bindings.<G6>]`.
   - секреты не переносятся: `convert` читает только `modelId`/`type`/
     `plan_type`/`slotId`/`cardId`/`gearportControl` (в плане секретные
     значения уже замаскированы); тест проверяет отсутствие
     `SN-SECRET-VALUE`/`SIG-SECRET-VALUE`/`СЕКРЕТ` в выводе.
   - ничего не пишет на диск; источник не трогает.

2. `crates/gearport-migrate/src/lib.rs`: подключён `pub mod convert;`.
3. `crates/gearport-migrate/Cargo.toml`: добавлена зависимость
   `toml = { workspace = true }` (обновлён `Cargo.lock` +1 строка).

Зона: только `crates/gearport-migrate/**` (+ неизбежный `Cargo.lock`).
План/детект/бэкап/песочница не тронуты.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-migrate` -
  80/80 тестов зелёные, из них 8 новых в `convert`:
  - `converts_verified_bindings_only`: 1 устройство, ключ
    `g502x-lightspeed` (modelId и слот-девайс нормализуются в один
    ключ), привязки только `G6`/`G7` (verified), `card` и `slot`
    дословно, модификатор `_m1` не мешает переносу;
  - `inferred_and_unparsed_do_not_become_bindings`: `scroll1`
    (inferred), `g1` (unmapped) и `weird slot` (unparsed) не становятся
    привязками, `unmapped_assignments` и `notes` заполнены;
  - `toml_round_trip`: `to_toml` -> `from_toml` -> равенство,
    `schema_version = 11`, вложенная таблица `[devices…bindings.G6]`;
  - `output_never_leaks_secret_values`: ни один секрет из входа не
    попадает в TOML;
  - `fails_on_unbuilt_plan`: `PlanNotBuilt` с ошибками плана;
  - `slug_tests` (2): `g502x_lightspeed` == `g502x-lightspeed`,
    разделители -> дефисы, прочие символы отбрасываются.
- `cargo-msvc.cmd clippy -p gearport-migrate --all-targets`: 0
  предупреждений по `convert.rs`. Предсуществующие 17+ ошибок
  `clippy -D warnings` в `sqlite_ro.rs`-тестовом коде (на чистом HEAD
  - 18) не тронуты и в эту волну не входили.
- `cargo-msvc.cmd fmt -p gearport-migrate`: файлы вне `convert.rs`
  откатаны (`git checkout`), `convert.rs` отформатирован,
  `fmt --check` по нему чист.

Осознанно НЕ сделано (вне объёма волны): CLI-подкоманда `convert`,
перенос `applicationId`/`autostart`/`language` (нет в `MigrationPlan`),
проверка `PhysicalDeviceKey` для ключей `devices` - ключи плана не
являются серийниками, а машинные ключи (G HUB не отдаёт serial) в
конфиге на этом этапе не нужны; это задача `apply` (контракт §1.3).

## Коммит

`wave12: migrate-convert` (git add -A в зоне волны).