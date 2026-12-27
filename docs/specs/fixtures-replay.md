# Формат фикстур и Replay — спецификация (WP1)

Дата: 27.12.2026. Основано на: `fixtures/README.md`, `crates/openlogi-fixture/src/`
(`lib.rs`, `manifest.rs`, `schema.rs`, `fs.rs`), `crates/openlogi-device/src/replay*`
(`backend.rs`, `channel.rs`, `barrier.rs`, `fixture.rs`, `slots.rs`),
`crates/openlogi-cli/src/cmd/fixture.rs` (+ `verify.rs`, `contribute.rs`,
`record_case.rs`, `record_profile.rs`), фикстуры `fixtures/devices/g502-x-lightspeed-001`
и `fixtures/devices/g512-001`, `docs/reports/wp0-build.md`.

## 1. Раскладка фикстур

Каталог `fixtures/devices/<device-slug>/`, в репозитории 20 каталогов. Три артефакта:

1. `manifest.json` — человекочитаемый паспорт устройства для реплея.
2. `profile.json` — `DeviceProfile`: состояние `usecase` (модули, маршруты по
   `device_unit_id`, настройки), без транспорта и протокола.
3. `cases/*.json` — кассеты (`HidCassette`), по одной на каждый
   `manifest.cases[].name`; у каждого устройства в выборке — 7 кассет
   (`backlight-state`, `dpi-info`, `feature-table`, `raw-battery`,
   `reprogrammable-controls`, `smartshift-status`, `wheel-mode`).

### 1.1 `manifest.json`

- `schema_version: 1`, `deny_unknown_fields` — неизвестное поле = ошибка (строгий
  парсинг через `openlogi_fixture::schema::validate_*`).
- `id`, `profile_id` — имя каталога и `profile.json` (= `<id>-profile`).
- `cases[]` — `{ name, channel, relationship }`; `relationship`
  (`device` / `receiver` + `device`) описывает, к какому узлу `inventory`
  привязана кассета.
- `inventory[]` — граф узлов: `device-1`, `receiver-1`, `crystal-1`; тип
  узла задаёт маршрут, вид `DeviceId` в реестре, покрытие реестра
  (`identity_ledger`) и возврат из `receiver` без `device`.
- `region_lock` (опц.) — регион (`AC/AC26`, `CN/HK`, `KR/TW/JP`); `privacy_domain`
  (опц.) — `synthetic_test_identity`; на `profile.json` не переносится (см. `fs.rs`).
- `identity_ledger[]` — ассерты реестра: `principal` (`kind`, `id`, `route` —
  `FixtureDeviceRoute`, serde `kind` в snake_case: `bolt {receiver, slot}`,
  `unifying {receiver, slot}`, `direct {vendor_id, product_id}`,
  `raw_hid {vendor_id, product_id, usage_page, usage_id}` — standalone
  raw-HID, прецедент G600; целевой G710+. Для G710 `usage_id` не
  зафиксирован до захвата волны «G710» — ledger-запись G710 до захвата
  невозможна, см. `devinfo-contract.md` §3)
  и `representations`
  (`device_unit_id` / `host_hidpp`) с `occurrences[]` (локализация
  `asset`/`field`, `count`). Обязательное правило: каждый случай кассеты
  должен быть покрыт записью реестра, иначе `validate` падает.

### 1.2 `profile.json`

Пример g512-001: маршрут `Direct { vendor_id: 1133, product_id: 49980 }`;
`fn_lock` и `report_rate` (`current: 1000`, `supported: [125..1000]`) поддержаны;
`dpi`, `smartshift`, `wheel`, `backlight` — `unsupported`; `hidpp10: false`.
`route` (`Direct`/`Receiver`/`Bluetooth*Dongle`) задаёт транспорт для
`record`/`replay`-цепочки.

## 2. Формат кассеты (`cases/<name>.json`)

```json
{
  "schema_version": 1,
  "name": "dpi-info",
  "channel": "target",
  "report_support": "short_and_long",
  "exchanges": [
    { "request_match": "exact",   "request": "10ff83b5030000",
      "response": "11ff83b5034f4c5201010207ff00000000000000", "required": true },
    { "request_match": "hidpp20", "request": "10010010000000",
      "response": "1101001004020000000000000000000000000000", "required": true }
  ]
}
```

- `name` — как в `manifest.cases[].name`.
- `channel` — `target` | `remote_device` | `dual` (серилизация: `"target"`,
  `"remote_device"`; `@{target,remote_device}` = `dual` — только для парного
  реплея).
- `report_support` — `short_and_long` (короткая 7-байтная форма) | `long_only`
  (длинная 20-байтная); это же поле журнал (`metadata`) для описания записи
  (`write_oids`).
- `exchanges[]` — упорядоченная последовательность: `request`/`response` —
  нижний регистр, только `0-9a-f`; `required` (по умолчанию `true`) —
  обязательность для `require_complete()`.

`request_match`:
- `exact` — точное совпадение байтов (HID++ 1.0 или любой точный запрос);
- `hidpp20` — сопоставление с нормализацией: байт `[3] & 0xF0` (нубл
  `sw_id`) скрывается; см. §4.1.

## 3. Как добавить новую фикстуру

1. Завести каталог `fixtures/devices/<slug>/` с тремя файлами.
2. `manifest.cases[].name` ↔ `cases/<name>.json` — 1:1; `relationship`
   ссылается на `inventory`; каталог обязан быть 1:1 с `inventory` —
   лишние файлы дают ошибку загрузки (проверяется `fs.rs`/`manifest.rs`).
3. Вписать в каталог устройства, зарегистрированного в реестре
   (`DeviceRegistry`), и подкрепить `identity_ledger` — иначе `validate`
   ругается на каждое `device_unit_id`/`host_hidpp` сопоставление.
4. Для теста запустить `cargo test -p openlogi-fixture` (парсинг и валидация
   схемы) и `cargo test -p openlogi-device --lib replay` (сопоставление кассеты).
   Критерий сборки: `cargo-msvc.cmd` (`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`,
   Visual Studio 2022 BuildTools через `VsDevCmd.bat`) — см. `docs/reports/wp0-build.md`;
   27.12.2026 MSVC-путь работает: `check -p openlogi-fixture` проходит.
5. Изменение кассеты/`report_support` обязательно для критического пути записи
   (`write_oids`) — иначе `ReplayRawWriter` вернёт `InvalidState "writes disabled"`.

## 4. Как работает Replay

### 4.1 Путь сопоставления

`ReplayBackend` (виртуальная топология: `NodePresence`, `OpenOutcome`,
`ReceiverSlot`/`ReceiverSlotState`, `ChannelConnection`) → `ReplayChannel`/
`ReplayRawHidChannel` (`perform_read`) → `RequestMatch` → `ReplayResponseBarrier`
→ `ReplayCompletion::require_complete()`.

1. Точный запрос (`0x10…`, `0x11…`) сначала сопоставляется с `exact`-ключом
   7-байтной записи (при совпадении по байтам).
2. Иначе — `Hidpp20`-нормализация: `byte[3] & 0xF0` (нубл `sw_id`); если ключ
   совпал, ответ дублируется через `rebind_software_id(response, request)`:
   байт `[3] & 0xF0` копируется из запроса в ответ, затем валидация
   корреляции (номер функции, `sw_id`) — иначе
   `ReplayError::UnmatchedRequest { actual, normalized }`
   ( пребывание `RequestMatch` и `UnmatchedRequest` дают две управляющие
   строки: `actual` и `normalized` —`10ff83b503…` против `…030000` → видно,
   какой нубл `sw_id` различается).
3. Написанный ответ: `barrier` (`ReplayResponseBarrier`) учитывает кассету
   (`register`, `reorder`, `hold`).
4. `require_complete()`: весь kассетный набор (`known_ticket_indices`) должен
   быть израсходован, иначе `UnconsumedExchanges { requests }`
   (нормализованные ключи).

### 4.2 Пишущие записи

`ReplayRawWriter { write_oids, allow_writes }`: `write_reports(report_id, payload)`
проходит только по `write_oids` из `report_support`; при `allow_writes: false` —
`ReplayError::InvalidState { asset: "writes", message: "writes disabled" }`.

### 4.3 Раннер и потребители

- `ReplayCompletion::require_complete()` — булева полнота + `UnconsumedExchanges`.
- `ReplayMismatch` — структурированный контекст ошибки (`request_index`,
  `request`, `normalized`, `candidates`, `matching_keys`) — готовый дельта-отчёт.
- CLI (`crates/openlogi-cli/src/cmd/fixture.rs`): `fixture contribute <slug>`
  (`contribute.rs`), `fixture record` (`record_case.rs`: `--corpus`,
  `--only`, `--profile VID/PID:SERIAL`, `record_profile.rs`),
  `fixture verify` (`verify.rs`) — открытие/валидация по каталогу.
- Потребители фикстур: `crates/openlogi-agent-core/src/watchers/{pairing,
  inventory}/replay_tests.rs`, `hardware/*`, `flow/test_support.rs` (воспроизведение
  через `openlogi-device::replay`).

## 5. Что нужно для дельта-раннера (сравнение исходящих записей)

Дельта-раннер: один и тот же агент-код (или два: текущий и эталонный) проигрывает
одну и ту же кассету; сравниваются исходящие записи (`written_reports()`)
побайтово и по составу ключей.

### 5.1 Что уже есть

- `ReplayChannelHandle::written_reports()` — журнал записей, ушедших в канал:
  `Vec<Vec<u8>>`, включая точные байты `0x10…` (по `report_support` и `device_id`);
  это готовый источник байт для диффа.
- `ReplayError::UnmatchedRequest { actual, normalized }` — строки `hex`
  (ниж. регистр) — готовая дельта: `actual` (`10ff83b5030000`) против `normalized`
  (`10ff83b5030000`, `0xF0`-замаскировано) — обучение «что ушло» без маски.
- `ReplayCompletion::require_complete()` + `UnconsumedExchanges { requests }` —
  булева полнота наистраивания кассеты.

### 5.2 Чего не хватает

1. **Сравнение полных байт вместо полноты.** `require_complete()` фиксирует
   только «израсходованы ли кассетные ключи» (даже если на выходе
   `byte[3]`-нубл другой), но не байты. На дельта-раннере `written_reports()`
   двух реализаций нужно сравнивать `byte[3]` напрямую ( `10010010000000`
   с `sw_id` `0x10` → `0x80`: при `0x10` [ глубоко ] [ … ] `require_complete()`
   пройдёт, а `written` нет).
2. **`exact`-ключ для `10 ff 0x83` (0x1b04, 0x11-ответ):** кассета
   `g502-x-lightspeed-001/cases/dpi-info.json` держит
   `{ "request_match": "exact", "request": "10ff83b5030000", ... }` — это
   путь `0x1b04` (`02:33 11.12.2026`, `10 ff 0x83` без `& 0xF0`), и
   `g512-001/cases/feature-table.json` для `10010000…`. Если реплей молча
   квенится `10 ff 0x83` через `& 0xF0`, дельта-раннер этого не заметит.
3. **`ReplayRawWriter` не пишет «отказ» в глобальный журнал:** при `allow_writes
   = false` ошибка `InvalidState` не попадает в `written_reports()` — дельта
   раннер должен логировать `UnmatchedRequest` / `InvalidState` отдельно.
4. **Двойной реплей ( BT + `Receiver*`):** кассеты `g502-x-…` (профиль `Direct`,
   `10 ff 0x83` → `0x1b04`) и `g512-…` (`direct 1133:49980`) не являются
   одной и той же кассетой; дельта-раннер обязан проверять пару кассет на
   одном устройстве — иначе `10 01 00 10 …` и `10 01 00 00 …` (глубокий
  `0x10` и `0x00`) различаются глазами, а не байтами.

### 5.3 Минимальный дельта-раннер (контуры)

1. `ReplaySession` (А) + `ReplaySession` (Б), одна кассета, два `ReplayBackend`.
2. Сравнение: `written_reports()` — полный байт второго аргумента (не `[3]&0xF0`).
3. Условный фейл при `UnconsumedExchanges { requests }` — полный `requests`
   (нормализованные ключи) — на худшем случае `0x1b04`-дневной путь
   [ `10 ff 0x83` ] для `0x1b04` (`02:33 11.12.2026`).
4. Критерий: одно обязательство, ` $(01)(00)` (`10 01 00 10 …`) `==` `[01][00]`
   `10 01 00 10/…` по байтам — не по `& 0xF0` (в §5.2.1).