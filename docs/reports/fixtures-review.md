# WP1 — Ревизия спецификации фикстур (`fixtures-replay.md`)

Дата: 2026-12-28
Ветка: `wave2/w8` (рабочее дерево `D:\work\gearport-wt\w8`)
Область: `docs/specs/fixtures-replay.md`, `crates/openlogi-fixture/src/**`,
`fixtures/devices/g502-x-lightspeed-001/**`, `fixtures/devices/g512-001/**`,
`crates/openlogi-device/src/replay/**`.
Код не менялся; только анализ и этот отчёт.

## 1. Итог

Спецификация описывает систему, которой в коде нет: почти все идентификаторы
полей и типов (`region_lock`, `privacy_domain`, `host_hidpp`, `inventory`,
`crystal-1`, `DeviceRegistry`, `ReplaySession`, `ReplayRawWriter{write_oids,
allow_writes}`, `known_ticket_indices`, `write_oids`, `perform_read`,
`candidates`, `matching_keys`, `request_index`) в репозитории не существуют.
Реальная реализация (`openlogi-fixture`, `openlogi-device::replay`) устроена
строже и иначе: совпадения строго `Exact` или `Hidpp20` (нормализация
снимает только низкий ниббл `byte[3]`; маска `& 0xF0` не используется),
`request_match` и `required` — обязательные поля JSON (дефолтов нет),
`require_complete()` блокируется только `required`-обменами.
Сборка проверена: `cargo-msvc.cmd` работает (см. раздел 7).

## 2. Хронология проверки (что сверено)

1. Прочитаны: `docs/specs/fixtures-replay.md`,
   `crates/openlogi-fixture/src/{lib,fs,schema,manifest,verify}.rs`,
   `crates/openlogi-device/src/replay*.{rs,*/}`.
2. Манифесты/профили/кассеты: `fixtures/devices/g502-x-lightspeed-001`,
   `fixtures/devices/g512-001` (20 каталогов × 7 кассет = 140 кассет;
   `dpi-info.json` — первый обмен `10ff83b5030000 -> 11ff83b5034f4c5201010207ff00000000000000`;
   `reprogrammable-controls.json` содержит `100100001b0400`).
3. Поиск по коду (git grep) подтвердил отсутствие: `region_lock`,
   `privacy_domain`, `host_hidpp`, `inventory` как поле `FixtureManifest`,
   `crystal-1`, `DeviceRegistry`, `ReplaySession`, `known_ticket_indices`,
   `write_oids`, `allow_writes`, `perform_read`, `candidates`, `matching_keys`,
   `request_index`, `remote_device`, `dual`, `@{target,remote_device}`,
   `"writes disabled"`.
4. Подтверждено присутствие: `ReportSupport::{ShortAndLong, LongOnly}`,
   `RequestMatch::{Exact, Hidpp20}`, `ReplayCompletion::require_complete`,
   `ReplayCompletion::written_reports()` (счётчик `written_reports: Vec<Vec<u8>>`),
   `ReplayError::{UnmatchedRequest, UnconsumedExchanges, InvalidState}`
   (`InvalidState` принимает произвольные `asset`/`message`; пары
   `asset: "writes", message: "writes disabled"` в коде нет).

## 3. Пофайловая сверка (расхождения)

### 3.1 `docs/specs/fixtures-replay.md` vs `crates/openlogi-fixture/src/**`

| # | Спецификация | Реальность (файл:строка) |
|---|---|---|
| 1 | `§1.1` `region_lock` в `manifest.json`; `§1.3` `проверка на Capability Validation` | Поля нет ни в `FixtureManifest` (`schema_version`, `id`, `profile_id`, `cases`, `identity_ledger` — `manifest.rs:18-31`), ни в `profile.json`. У `FixtureManifest` стоит `#[serde(deny_unknown_fields)]`. |
| 2 | `§1.1` `privacy_domain` | Не существует. |
| 3 | `§1.1` `inventory[]` — граф узлов `device-1`, `receiver-1`, `crystal-1` | Поля `inventory` в манифесте нет; в `profile.json` есть `inventories[]` (список хост-контроллеров, `paired[].hidpp10`); `crystal-1` нигде не встречается. Манифест привязывает кассеты через `identity_ledger[].principal`, а не «узлы». |
| 4 | `§1.1` `host_hidpp` как вид `representations` | Не существует. Примитивы `FixturePrincipal` (`manifest.rs:74-87`): `Receiver { id }` или `Device { id, route }`, где `route` — `Bolt`/`Unifying`/`Direct { vendor_id, product_id }`/`RawHid { … }`. |
| 5 | `§1.1` «`id`, `profile_id` — имя каталога и `profile.json` (= `<id>-profile`)» | Частично: `fs.rs:96-102` проверяет `имя каталога == manifest.id`, но `profile_id` — произвольная строка; совпадения с `<id>-profile` и связь с `profile.json` проверяются только `verify_detailed` (`verify.rs:139-161`) — сверка `profile_id` ↔ `profile.id`. |
| 6 | `§2` `channel`: `target` \| `remote_device` \| `dual`, `@{target,remote_device}` | `HidCassette.channel` — свободный `String` (`schema.rs:898-900`); во всех 140 кассетах только `"target"`. |
| 7 | `§2` `report_support` — «это же поле журнал (`metadata`) для описания записи (`write_oids`)» | `report_support` — только `short_and_long`/`long_only` (`schema.rs:775-781`); никаких `metadata`/`write_oids`. |
| 8 | `§2` `required` (по умолчанию `true`) | `required: bool` в `CassetteExchange` (`schema.rs:882-884`) — обязательное поле без `#[serde(default)]`; в `g502` все 63 обмена — `"required": true`. |
| 9 | `§3.3` «Вписать в каталог… зарегистрированного в реестре (`DeviceRegistry`)» | Тип `DeviceRegistry` не существует; в `openlogi-fixture` есть `FixtureManifest::validate` и `FixtureVerificationError::verify_detailed`. |
| 10 | `§3.3` «`ругается на каждое` `device_unit_id`/`host_hidpp` сопоставление» | `normalize_hidpp20` (`schema.rs:844-849`): маскируется только нижний ниббл `byte[3]` (`& 0xf0`), при `len() >= 4` и первом байте `0x10 \| 0x11`. Маска `0xF0` для «сопоставления» нигде не применяется. |

### 3.2 `fixtures/devices/g502-x-lightspeed-001`

* 7 кассет (`backlight-state`, `dpi-info`, `feature-table`, `raw-battery`,
  `reprogrammable-controls`, `smartshift-status`, `wheel-mode`); имя файла
  == `manifest.cases[].name` (`fs.rs:175-232` — 1:1, лишние файлы =
  `LoadError::Structure`).
* `report_support = "short_and_long"` во всех 7; `channel = "target"`.
* Первый обмен `dpi-info.json`: `request: "10ff83b5030000"` (7 байт,
  `request_match = exact`, `response: "11ff83b5034f4c5201010207ff00000000000000"`
  — 20 байт).
* `reprogrammable-controls.json` содержит `request: "100100001b0400"`.
* В `profile.json`: `id = "g502-x-lightspeed-001-profile"`, маршрут
  `{"Unifying": {"receiver_uid": "4F4C5201", "slot": 1}}`.

### 3.3 `fixtures/devices/g512-001`

* 7 кассет; `report_support = "long_only"`, `channel = "target"`.
* Все обмены — `request_match = "hidpp20"`, 20-байтные `0x11`-запросы
  (например `11ff001000…`); `0x10`-запросов нет, поэтому короткие
  `exact`-совпадения невозможны.
* `profile.json`: `id = "g512-001-profile"`, маршрут
  `{"Direct": {"vendor_id": 1133, "product_id": 49980}}`.

## 4. сверка §3 (пути/команды)

| Утверждение | Статус |
|---|---|
| `cargo test -p openlogi-fixture` (парсинг и валидация схемы) | Валидно: `fs::tests`, `manifest_tests`, `schema::tests`, `protocol_identity_tests`, `identity_tests`, `generate_tests` — 33 теста, все зелёные (см. §7). |
| `cargo test -p openlogi-device --lib replay` (сопоставление кассеты) | Валидно по имени модуля (`replay/tests.rs` 965 строк, `replay/session_replay_tests.rs` 1033 строки; включены `mod tests` / `mod slot_state` и `fn…*`-хелперы). Запуск — §7. |
| `cargo-msvc.cmd` (`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`, VS2022 BuildTools, `VsDevCmd.bat`) | Работает: `check -p openlogi-fixture` — `CARGO_EXIT=0`. |

## 5. Пошаговый план первого `replay`-теста (по фактическому API)

**Цель:** предсказать поведение `ReplayBackend` на реальных байтах
`g502-x-lightspeed-001` без устройства; защита от регрессий
совпадения/завершения.

1. **Инстанс** — `ReplayBackend::new(topology, cassettes)`
   (`replay/backend.rs:165`): `ReplayTopology { channels, nodes, … }`;
   `ReplayTopology::for_device` / `from_profile` требует ровно 1 инвентарь
   и 1 маршрут (`replay/fixture.rs:55-110`).
2. **Канал** — `ReplayChannel { node_id, channel: "target",
   report_support, exchange_count }` (`backend.rs:92-141`) или
   `ReplayRawHidChannel { vendor_id, product_id, report_support, cassette,
   … }` (`backend.rs:195-232`).
3. **Открытие** — `backend.open(node_id)` → канал (`Default`/`Connected`)
   (`backend.rs:246-279`); `ReplayChannelHandle::written_reports()` —
   журнал (`Vec<Vec<u8>>`).
4. **Сообщение** — `write_report`/`send_request` → `CassetteState::respond`
   (`channel.rs:107-152`): сначала `Exact` (полное совпадение байтов,
   `channel.rs:110-111`), затем `Hidpp20` (`byte[3] &= 0xf0`,
   `channel.rs:112-120`); нет совпадения → `ReplayError::UnmatchedRequest {
   actual, normalized }`.
5. **Ответ** — `rebind_software_id(response, actual[3] & 0x0f)`
   (`channel.rs:200-207`): `response[3] = (old & 0xF0) | (actual[3] & 0x0F)`
   (если `response[2] != 0xFF`); при `response[2] == 0xFF` — `response[4]`.
   Поведение подтверждено тестом `hidpp20_rebinds_normal_and_error_responses`.
6. **Завершение** — `ReplayCompletion::require_complete` (`channel.rs:349-351`):
   `unconsumed_required` (`channel.rs:158-162`) + `slot_state_errors`
   (`channel.rs:161`) + `unmatched_requests` → `UnconsumedExchanges {
   requests }`.

## 6. Тестовые векторы (из реальных кассет)

| # | Ввод (байты) | Ожидание |
|---|---|---|
| V1 | `10ff83b5030000` (7 B, `exact`) | `Exact`-совпадение с `dpi-info.json`; ответ `11ff83b5034f4c5201010207ff00000000000000` (20 B). |
| V2 | `10010010000000` (7 B) + `request_match = hidpp20` | Нормализация `10010010`; ключ `hidpp20:10010010000000`; совпадение; `rebind_software_id` оставляет `response[3]` без изменений. |
| V3 | `10010011000000` (`sw_id = 0x1`) | Нормализация в `10010010000000`; `Hidpp20`-совпадение; `response[3] = 1`. |
| V4 | `10010010FFFF00` (мусорный `sw_id`) | Нормализация по `byte[3] & 0xf0`; если ключ не найден → `UnmatchedRequest { actual: "10010000ffff00 …", normalized: … }`. |
| V5 | Запрос без кассеты (`Response = None`) | `Ok(())` только для `required = false`-обменов; для `required = true` → `UnconsumedExchanges { requests: ["exact:…"] }`. |
| V6 | `channel = "long_only"` (`g512`) + `0x10`-запрос | `ReportValidationError::ShortOnLongOnly` на записи; в `Replay`-живом пути — нет `Exact`-очереди → `UnmatchedRequest`. |

## 7. Проверка сборки (`cargo-msvc.cmd`)

 `D:\work\gearport\cargo-msvc.cmd` = `VsDevCmd.bat -arch=amd64 -host_arch=amd64`
+ `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc` + `cargo %*`.

* `cargo-msvc.cmd check -p openlogi-fixture` — `CARGO_EXIT=0`.
* `cargo-msvc.cmd test -p openlogi-fixture --lib` — 33 passed, 0 failed,
  `CARGO_EXIT=0` (включая `manifest_tests`, `schema::tests`,
  `protocol_identity_tests`, `identity_tests`, `fs::tests`).
* `cargo-msvc.cmd test -p openlogi-device --lib replay` — 83 passed, 0 failed,
  `CARGO_EXIT=0` (включая `replay::tests::slot_state::*`,
  `replay::tests::hidpp20_rebinds_normal_and_error_responses`,
  `replay::session_replay_tests::*`, `inventory::replay_tests::*`).

## 8. Выводы

1. Спецификация `fixtures-replay.md` описывает сущности, которых нет в коде
   и фикстурах (`region_lock`, `privacy_domain`, `host_hidpp`,
   `DeviceRegistry`, `ReplaySession`, `known_ticket_indices`, `write_oids`).
2. Реальный контракт (`openlogi-fixture` + `replay`) проще и строже: два
   вида совпадения (`Exact`, `Hidpp20` с `byte[3] & 0xf0`), `required` —
   обязательное поле, `rebind_software_id` для `Hidpp20`, `report_support`
   — регистр на запись (`ShortOnLongOnly`), а не журнал.
3. Первые тесты следует строить на разделах 5-6 настоящего отчёта.
