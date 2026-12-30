# 72h-C-w8b: поправка контрактов по итогам contracts-review (WP7)

Дата: 28.12.2026. Ветка: `wave6/w8`. Область: `docs/specs/devinfo-contract.md`,
`docs/specs/migrate-contract.md`, `docs/specs/fixtures-replay.md` — только
документы, код не менялся. Основание: `docs/reports/contracts-review.md`
(WP7). Секции `g710-protocol.md` (H2, L1, L4) вне зоны этой волны — не
трогались.

## Что сделано

### H1. `migrate detect --json` — один владелец формы

- `devinfo-contract.md` §8 переписан: собственные примеры `detect`/`plan`
  (`devices[]`, `lint[]`, `PROFILE_CLASH`, `mapping`) удалены; раздел стал
  ссылочным — форма `data` и коды принадлежат `migrate-contract.md`
  (правило single source of truth).
- `migrate-contract.md` §1.1 и §8: `DetectionReport` явно обёрнут в обложку
  `devinfo-contract.md` §1 (`schema_version`/`ok`/`data`); `kind:
  "gearport-migration-detection"` остался внутри `data`, дубль
  `schema_version` в теле отчёта убран.

### H3. `RawHid`-маршрут в контрактах идентификации

- Проверено кодом (только чтение): `FixtureDeviceRoute::RawHid { vendor_id,
  product_id, usage_page, usage_id }` — `gearport-fixture/src/manifest.rs:125`,
  serde `kind` в snake_case (`raw_hid`); `DeviceRoute::RawHid` и
  `Display` (`raw {vendor}:{product} usage {page}:{usage_id} ({identity})`) —
  `gearport-core/src/hid/route.rs:69,251`.
- `fixtures-replay.md` §1.1: `principal.route` перечислен по коду —
  `bolt {receiver, slot}`, `unifying {receiver, slot}`,
  `direct {vendor_id, product_id}`, `raw_hid {vendor_id, product_id,
  usage_page, usage_id}`; пометка: для G710 `usage_id` не зафиксирован до
  захвата волны «G710», ledger-запись G710 до захвата невозможна.
- `devinfo-contract.md` §3: абзац о `DeviceRoute::RawHid` и том, что `id`
  для G710+ не финален до захвата (`g710-protocol.md` §3, §7).

### M1. `status: rolled_back`

`migrate-contract.md` §3: в схему `MigrationPlan` добавлено опциональное
`status: ["applied", "rolled_back"]` с явными писателями (`apply` →
`applied`, `rollback` → `rolled_back`); §1.5 ссылается на поле.
`additionalProperties: false` соблюдается (поле внутри `properties`).

### M2. Хэши — одно имя

`migrate-contract.md`: `items[].sha256` — единое имя в §1.2 (формулировка
«хэш ТЕКУЩЕГО состояния цели»), §1.4 (`verify` сверяет с `items[].sha256`
соответствующего `item_id`; `plan.target_sha256` убран как несуществующее
поле), инвариант §3 («пустой `items[].sha256` запрещён»). Хэш артефакта
из §1.2 явно отделён (`backup[].sha256` — хэш копии).

### M3. Коды выхода

- `migrate-contract.md` §7: таблица «код + команда + значение»; `2` =
  «нет источника» для `migrate`, оговорка про `list` («нет железа»).
- `devinfo-contract.md` §1: реестр `migrate` (2-6) признан единственным
  согласованным исключением к обложке `0`/`1`.
- Конфликт «`conflict_ghub_lgs` vs `PROFILE_CLASH`» закрыт H1: после
  удаления `PROFILE_CLASH` из `devinfo-contract.md` §8 имя одно.
- §1.3/§1.4: «ненулевой код» заменён на конкретные коды 5/6 со ссылками.

### M4. `--refresh`, `--force`

`migrate-contract.md` §1: дополнено — `--refresh` и `--force` объявлены
как флаги `apply`; §7: код 4 помечен «не срабатывает с `--refresh`»;
инвариант §3 ссылается на `--force`, логируемый в `ApplyReport`.

### M5. `ApplyReport` / `VerifyReport`

`migrate-contract.md`: новая секция 9 (приложение B) с JSON-формами
`ApplyReport` (`kind: gearport-migration-apply`, `written[]`/`skipped[]`/
`failed[]`, `force_used`) и `VerifyReport` (`kind: gearport-migration-verify`,
`ok`, `mismatches[]`), печатаются в обложке `ok`/`data` только с `--json`.
§1.3/§1.4 ссылаются на приложение B.

### M6. `usage_id` G710

`devinfo-contract.md` §6: заголовок примера помечен «после волны «G710» и
захвата (`usage_id` подтверждён); `ff00:0000` и `(transient)` -
плейсхолдеры до захвата».

### L2. `private_suppressed` в примере §6

`devinfo-contract.md` §6: текст приведён в соответствие — поле выводится
в обложке по умолчанию (§4), в примерах намеренно опущено для краткости
(выбранный вариант отчёта: «оставить только в тексте»).

### L3. Опечатки / дубли

- `migrate-contract.md` §2.1: «скляры» → «скалярные поля»; §4.1:
  «Скаляры контекста» → «Скалярные поля контекста».
- §4.3: «префикс `sha256`» → «первые 8 символов `sha256`» (унифицировано с
  §2.1); пометка: `serial_hash8` отладочный, в `plan` не используется.
- §2.2: дубль `mobile.service_guid` («не мигрировать») убран; остаётся
  один список — «Запрещено» в §4.2 (с пояснением).
- `reportrate` (тег LGS XML) vs `report_rate` (свойство/`capabilities`):
  примечание в §4.2 — единое написание `report_rate`, `reportrate`
  сохраняется только как имя тега.

### Не трогали (вне зоны задачи)

- H2, L1, L4 — правки `g710-protocol.md` §8/§9; секция в эту команду не
  входила. Для волны G710: переписать пример под `fixtures-replay.md` §1.1
  (объекты `cases[]`, `profile_id: "<id>-profile"`, `inventory[]`,
  ledger-объекты; `RawHid`-принципал теперь описан в контрактах).
- `device_unit_id`-наименование полей в `fixtures-replay.md` §1.1 не
  менялось (отчёт не открывал).

## Проверка

- Дерево до правок чистое (`git status` — пусто), ветка `wave6/w8`.
- Проверено кодом (чтение): `gearport-fixture/src/manifest.rs`
  (`FixtureDeviceRoute`), `gearport-core/src/hid/route.rs` (`RawHid`,
  `Display`), `fixtures/devices/g512-001/manifest.json` (фактическая
  форма `cases[]`, `identity_ledger`).
- Правки кросс-сверены по ссылкам: `devinfo-contract.md` §1/§3/§6/§8 ↔
  `migrate-contract.md` §1/§1.1-§1.5/§2/§3/§4/§7/§8/§9 ↔
  `fixtures-replay.md` §1.1.
- Сборка/тесты не запускались: изменения только в `*.md`; `cargo-msvc.cmd`
  не потребовался.

## Коммит

`wave6: contracts-fix` (этот файл + три спецификации). Без пуша, без
мержа.