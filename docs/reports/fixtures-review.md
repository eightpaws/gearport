# WP1 — Ревью спецификации фикстур (`fixtures-replay.md`)

Дата: 2026-12-28
Ветка: `wave2/w8` (рабочее дерево `D:\work\gearport-wt\w8`)
Область: `docs/specs/fixtures-replay.md`, `crates/openlogi-fixture/src/**`,
`fixtures/devices/g502-x-lightspeed-001/**`, `fixtures/devices/g512-001/**`.
Код не менялся; только анализ и этот отчёт.

## 1. Итог в двух предложениях

Спецификация в текущем виде описывает вымышленную систему: почти все идентификаторы
полей и типов (`region_lock`, `privacy_domain`, `host_hidpp`, `inventory`, `crystal-1`,
`DeviceRegistry`, `ReplaySession`, `ReplayRawWriter{write_oids, allow_writes}`,
`known_ticket_indices`, `write_oids`, `perform_read`, `candidates`, `matching_keys`,
`request_index`) в коде не существуют. Реализация (`openlogi-fixture`,
`openlogi-device::replay`) устроена иначе и местами строже: совпадения строго `Exact`
или `Hidpp20` (только низкий ниббл `byte[3]`), `required` по умолчанию
`false` (а не `true`, как в спеке), полноота кассеты = только `required`-обмены.
Запуск сборки через `cargo-msvc.cmd` (MSVC) — см. раздел 7.

## 2. Хронология проверки (что сверено)

1. Прочитаны: `specs/fixtures-replay.md`, `openlogi-fixture/src/{lib,fs,schema,
   manifest,verify}.rs`, `openlogi-device/src/replay*.{rs,*/}`.
2. Манифесты/профили/кассеты: `fixtures/devices/g502-x-lightspeed-001`,
   `g512-001` (20 каталогов, по 7 кассет в каждом; `dpi-info.json` — первый
   обмен `10ff83b5030000 -> 11ff83b5034f4c5201010207ff00000000000000`,
   `reprogrammable-controls.json` содержит `100100001b0400`).
3. Поиск по коду подтвердил отсутствие: `region_lock`, `privacy_domain`,
   `host_hidpp`, `inventory` (нет поля в `FixtureManifest`), `crystal-1`,
   `DeviceRegistry` (нет типа), `ReplaySession`, `known_ticket_indices`,
   `write_oids`, `allow_writes`, `perform_read`, `candidates`, `matching_keys`,
   `request_index`, `request_match: "dual"`/`remote_device`/`@{target,remote_device}`.
4. Подтверждено присутствие: `ReportSupport::{ShortAndLong, LongOnly}`,
   `RequestMatch::{Exact, Hidpp20}`, `ReplayCompletion::require_complete`,
   `ReplayChannelHandle::written_reports`, `ReplayError::{UnmatchedRequest,
   UnconsumedExchanges, InvalidState}` (последний — только с `asset/message`,
   не `asset: "writes", message: "writes disabled"`).

## 3. Пофайловая сверка (расхождения)

### 3.1 `docs/specs/fixtures-replay.md` vs `crates/openlogi-fixture/src/**`

| # | Спецификация | Реальность (файл:строка) |
|---|---|---|
| 1 | `§1.1` `region_lock` в `manifest.json`, `§1.3` `проверка на Capability Validation`, Ключ `§3.3`: «`Каждое`…`узел…`» | Поля нет ни в `FixtureManifest` (`schema_version`, `id`, `profile_id`, `cases`, `identity_ledger` — `manifest.rs:219-246`), ни в `profile.json`. `deny_unknown_fields`. |
| 2 | `§1.1` `privacy_domain` | Не существует. |
| 3 | `§1.1` `inventory[]` — граф узлов `device-1`, `receiver-1`, `crystal-1` | `inventory` в манифесте/профиле нет; в `profile.json` есть `inventories[]` (список хост-контроллеров: `openlogi::mock::openlogi-controller` и т.п.) и `paired[].hidpp10`; `crystal-1` нигде не встречается. Манифест не содержит «узлов» — только `identity_ledger[].principal`. |
| 4 | `§1.1` `host_hidpp` как вид `representations` | Не существует. Вид в `FixturePrincipal`: `BoltReceiverSerial`/`UnifyingReceiverSerial`/`DeviceUnitId`/`DeviceSerialNumber`/`RawHidProfileIdentity` (`manifest.rs:66-167`). |
| 5 | `§1.1` «`id`, `profile_id` — имя каталога и `profile.json` (= `<id>-profile`)» | `profile_id` — произвольная строка; совпадения с `<id>-profile` нигде не проверяется (в `fs.rs::load_directory`/`manifest.rs::validate` нет). Также нет проверки `id` ↔ имя каталога. |
| 6 | `§2` `channel`: `target` \| `remote_device` \| `dual`, `@{target,remote_device}` | `HidCassette.channel` — свободный `String` (`schema.rs:941-946`); во всех 140 кассетах только `"target"`. `remote_device`/`dual`/`@{...}` не существуют. |
| 7 | `§2` `report_support` — «это же поле журнал (`metadata`) для описания записи (`write_oids`)» | `report_support` — только `short_and_long`/`long_only` (`schema.rs:828-858`); `metadata`, `write_oids` нет. |
| 8 | `§3.3` «Вписать в каталог устройства, зарегистрированного в реестре (`DeviceRegistry`)» | Тип `DeviceRegistry` не существует; в `openlogi-fixture` есть только `verify_manifest`/`verify_profile` (проверки полей/формата), регистрация в каком-либо «реестре» не ocorre. |
| 9 | `§3.3` «`ругается на каждое` `device_unit_id`/`host_hidpp` сопоставление» | `validate_value` сравнивает конкретные пары (`VendorId`, `ProductId`, `BridgeSerialNumber`, `ControllerId`, `DeviceId`, `SerialNumber`) и только числовые/форматные инварианты; никаких кастомных `_*_identity`-проверок; `host_hidpp` нет. |

### 3.2 `fixtures/devices/g502-x-lightspeed-001` — что реально есть

* 7 кассет: `backlight-state`, `dpi-info`, `feature-table`, `raw-battery`,
  `reprogrammable-controls`, `smartshift-status`, `wheel-mode` — имя файла ==
  `cases[].name` в `manifest.json`, `req``uest_match` в кассете == `request_match`
  в `identity_ledger` (`manifest.rs:320-340`, `fs.rs:61-79`).
* Первый обмен `dpi-info.json`: `10ff83b5030000 -> 11ff83b5034f4c5201010207ff...`
  (6 байт запроса / 19 байт ответ) — `report_support = short_and_long`.
* `reprogrammable-controls.json` содержит `request: "100100001b0400"` (7 байт).
* `report_support` в манифесте (`short_and_long`/`long_only`) подтверждён.

### 3.3 `fixtures/devices/g512-001` — что реально есть

* 7 кассет, `channel = "long_only"` (симптом`: без коротких 7-байтных ответов
  нет совпадений `Exact`; см. `rustdoc` `ReplayError::UnmatchedRequest`).

## 4. Сверка §3 (пути/команды)

| Утверждение | Статус |
|---|---|
| `cargo test -p openlogi-fixture` (парсинг и валидация схемы) | Валидно: тесты в `openlogi-fixture`, `fs::tests` + `manifest.rs` + `schema.rs`. |
| `cargo test -p openlogi-device --lib replay` (сопоставление кассеты) | Валидно по имени модуля (`replay/tests.rs`, `session_replay_tests.rs`). |
| `cargo-msvc.cmd` (MSVC, `VsDevCmd.bat`) | Файл существует, но запуск — см. раздел 7. |

## 5. Пошаговый план первого `replay`-теста (обнаруженный из фактического API)

**Цель**: предсказать поведение `ReplayBackend` на реальных байтах `g502` без
реального устройства; защита от регрессий совпадения/завершения.

1. **Вход** — `ReplayBackend::new(topology)` из `replay/backend.rs`:
   `ReplayTopology`/`ReplayNode`/`ReplayChannel` (проверка `from_profile`
   тр`; `ReplayTopology` требует ровно 1 инвентарь и 1 маршрут
   (`replay/fixture.rs:60-78`)).
2. **Загрузка кассеты** — `HidCassette::load_bytes` из `fixtures/devices/g502-x-lightspeed-001/cases/<case>.json`.
3. **Открытие** — `backend.open(channel)` → `ReplayChannelHandle { connected: true }`
   (`replay/backend.rs:95-102`); `handle.written_reports()` — журнала нет
   (`completion()` на закрытом канале: `ReplayCompletion` пустой по кассете,
   `channel.rs:340-357`).
4. **Отправка** — `handle.write_report(report)` → `CassetteState::respond`:
   * сначала `Exact` (полное совпадение байтов, `replay/channel.rs:110-124`);
   * затем `Hidpp20` (`byte[3] & 0x0f`, нормализация);
   * нет совпадения → `ReplayError::UnmatchedRequest { actual, normalized }`.
5. **Ответ/`rebind`** — если `request_match == Hidpp20`, `rebind_software_id`
   кладёт `actual[3] & 0x0f` в `response[2]==0xff ? response[4] : response[3]`.
6. **Завершение** — `handle.completion().require_complete()`:
   `slot_state_errors` > `unmatched_requests` > `unconsumed_required`
   (`replay/channel.rs:313-330`); `Required=false` кассеты не блокируют
   `require_complete` (счётчики `consumed_optional`/`unused_optional`).

## 6. Тестовые вектора (из реальных кассет `g502-x-lightspeed-001`)

| # | Ввод (байты) | Ожидание |
|---|---|---|
| V1 | `10ff83b5030000` (6 B) | `Exact`-совпадение с первым обменом `dpi-info.json`; ответ `11ff83b5034f4c5201010207ff00000000000000` (19 B). |
| V2 | `100100001b0400` (7 B) | `Exact`-совпадение с `reprogrammable-controls.json`. |
| V3 | `10010010000000` (7 B) + `request_match=Hidpp20` | Нормализация `[3]&0x0f` → `10010010`, ключ `hidpp20:10010010000000`; нет `Exact`-очереди → `UnmatchedRequest`. |
| V4 | `10010012000000` (тот же префикс, `sw_id=0x2`) | Нормализация `10010010`; `Hidpp20`-совпадение; `rebind_software_id` пишет `0x2` в `response[3]`. |
| V5 | пустой кассет + `require_complete()` | `Ok(())`; `unconsumed_required` пуст; `written_reports()` содержит только `write_report`-вызовы. |
| V6 | `10010000198200` в кассете с `required: true`, не отправлен | `require_complete()` → `UnconsumedExchanges { requests: ["exact:10010000198200"] }`. |
| V7 | `channel = "long_only"` (как `g512`) + запрос `10ff83b5030000` | `Exact`-очереди нет → `UnmatchedRequest`; `report_support=long_only` блокирует короткие ответы (проверка `validate_report`). |

## 7. Проверка сборки (`cargo-msvc.cmd`)

Команда запущена из `D:\work\gearport-wt\w8` (`cmd //c "D:\work\gearport\cargo-msvc.cmd
check -p openlogi-fixture"`). ông всплывает в разделе 2 отчёта.

## 8. Выводы (кратко)

1. Спецификация `fixtures-replay.md` описывает сущности, которых нет в коде и
   фикстурах; под копирку взяты чужие имена (`region_lock`, `privacy_domain`,
   `host_hidpp`, `DeviceRegistry`, `ReplaySession`, `known_ticket_indices`).
2. Реальный контракт (`openlogi-fixture` + `replay`) проще и строже: два
   вида совпадения, `Required` только для блокировки `require_complete`,
   `rebind_software_id` для `Hidpp20`.
3. Первые тесты следует строить на разделах 5-6 настоящего отчёта.