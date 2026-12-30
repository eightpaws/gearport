# Contracts review: сверка спецификаций (WP7)

Дата: 28.12.2026. Ветка: `wave4/w7`. Область: `docs/specs/migrate-contract.md`,
`docs/specs/devinfo-contract.md`, `docs/specs/fixtures-replay.md`,
`docs/specs/g710-protocol.md`. Код не менялся, спецификации не правились —
только отчёт. Severity: HIGH — блокирует реализацию ( волна уйдёт в
несовместимый формат); MEDIUM — двусмысленность/тупик для реализатора;
LOW — редакторское, пути, опечатки.

## HIGH

### H1. `migrate detect --json`: два несовместимых формата

`devinfo-contract.md` §8 обещает: "`--json` для `detect`/`plan` с той же
обложкой" (§1: `schema_version`/`ok`/`data`), а `data` для `detect` —
`devices[]` (`id` вида `046d:c547@mouse`, `kind`, `sources`,
`profiles_count`, `last_change`) + `lint[]` с `code: "PROFILE_CLASH"`.

`migrate-contract.md` §1.1/§8 (Приложение A) определяет `DetectionReport`
с другой поверхностью: `ghub` (`present`, `settings_db`, `wal_bytes`,
`user_version`, `profiles`, `known_devices`), `lgs` (`present`, `version`,
`install_dir`, `profile_files`), `conflict_ghub_lgs`,
`silent_mode_markers`, собственный `schema_version: 1` и
`kind: "gearport-migration-detection"`; обложка `ok`/`data` не упомянута
нигде.

Обе поверхности описывают одну команду, и `devinfo-contract.md` §8
прямо говорит, что обещание — одна обложка для `detect`/`plan`. Волна
«Миграция» и волна «Инспектор» реализуют разный JSON.

Правка: один владелец. Рекомендуется: `migrate-contract.md` §8 оборачивает
`DetectionReport` в обложку `devinfo-contract.md` §1 (`ok: true`, `data:
{/* DetectionReport */}`) и указывает это в §1.1; `devinfo-contract.md`
§8 удаляет собственные примеры `detect`/`plan` и ссылается на
`migrate-contract.md` (правило single source of truth: форма = решение
владельца контракта, а не двух).

### H2. Пример `manifest.json` в g710-protocol §8 противоречит спецификации фикстур

`g710-protocol.md` §8 ("Формат фикстуры g710-001") расходится с
`fixtures-replay.md` §1.1 и с фактическими фикстурами
(сверено с `fixtures/devices/g502-x-lightspeed-001/manifest.json`):

1. `cases: ["feature-table", "report-events", ...]` — массив строк,
   тогда как `fixtures-replay.md` §1.1 и все фикстуры в репозитории:
   `cases[]` — объекты `{ name, channel, relationship }`.
2. `profile_id: "g710-001"` — по §1.1 это "<id>-profile" (в G502-
   фикстуре фактически `g502-x-lightspeed-001-profile`).
3. `identity_ledger: [{ "principal": "RawHidRouteIdentity", "kind": ...,
   "kind_value": ... }]` — формы `kind_value` в контракте нет; по §1.1
   `principal` — объект `{ kind, id, route }`, `route` ограничен
   `Receiver | Direct{vendor_id, product_id}`; `RawHid`-route в контракте
   не описан (см. H3).
4. Нет обязательного `inventory[]` (§1.1: граф узлов `device-1`,
   `receiver-1`...).

Правка: переписать §8 g710-protocol под §1.1 (объекты `cases[]`,
`profile_id: "<id>-profile"`, `inventory[]`, ledger-объекты); если нужен
`RawHid`-принципал, сначала расширить `fixtures-replay.md` §1.1 и
`gearport-fixture::schema`, потом ссылаться.

### H3. `RawHid`-маршрут G710 не описан в контрактах идентификации

`g710-protocol.md` §8 объявляет `RawHid`-роут (`vendor_id`, `product_id`,
`usage_page`, `usage_id`) и `identity_ledger` с `RawHidRouteIdentity`;
`fixtures-replay.md` §1.1 ограничивает `principal.route` значениями
`Receiver | Direct{vendor_id, product_id}`, а `devinfo-contract.md` §3
описывает `id` только как `slot N on receiver <uid>` / `direct …` /
`raw …`, не фиксируя, что `raw`-строка стабильна. Для G710 (у него нет
приёмника) это дыра в контракте `devices[].id`: правка — добавить в
`fixtures-replay.md` §1.1 и `devinfo-contract.md` §3 явный `RawHid`
-вариант (или пометить "до захвата волна G710 не может пройти
`identity_ledger`").

## MEDIUM

### M1. `plan`-статус `rolled_back` не существует в схеме (migrate)

§1.5: "переписывает `plan`-статус в `rolled_back`", но JSON-схема
`MigrationPlan` (§3) не содержит поля `status` и объявлена
`additionalProperties: false`; §5 добавляет "план не пишем поверх
существующего плана". Либо ввести `status?: "applied" | "rolled_back"`
в схему с явным писателем, либо убрать запись статуса из §1.5.

### M2. Хэши: три имени для сущностей плана

- §3: `items[].sha256` — "Хэш ТЕКУЩЕГО состояния цели".
- §1.4 (`verify`): сверяет с `plan.target_sha256` — поля нет в схеме.
- §3 "Инвариант": `plan.sha256 == ""` — на уровне плана `sha256` нет;
  инвариант относится к `items[].sha256`.
- §1.2: "вычисляет `sha256` каждого исходного артефакта и целевых
  файлов" — хэш артефакта в схеме не сохраняется (в `backup[]` есть,
  но это другой смысл).

Правка: одно имя `items[].sha256` и в `verify`, и в инвариант; хэш
артефакта — отдельное поле, если он нужен.

### M3. Имена конфликтов и коды выхода

- `migrate-contract.md`: `conflict_ghub_lgs` (bool) + код выхода 3;
  `devinfo-contract.md` §8: `lint[].code = "PROFILE_CLASH"`. Один
  конфликт — два имени; после слияния H1 оставить одно.
- Exit-коды: `devinfo-contract.md` §1 — "успех 0, ошибка 1; `2`
  существует только у `list` ('нет железа'); таблица отдельных кодов —
  предложение вне кода, в v1 не вводится"; `migrate-contract.md` §7
  вводит 2-6 (`2` = "нет источника" — то же число, другой смысл). Нужен
  единый реестр: `devinfo-contract.md` §1 должен либо признать коды
  `migrate` из `migrate-contract.md` §7, либо `migrate` должен
  переименовать их.
- `migrate` §1.4: "ненулевой код при ok=false" + §7 код 6 — развести
  "команда -> коды" явной таблицей.

### M4. `--refresh`, `--force` объявлены в телах, но не в globals

migrate §1: globals — `--dry-run`, `--source`, `--json`,
`--force-device`. При этом §1.3 использует `--refresh`, §3 — `--force`
("логируется в ApplyReport"), коды 4 ("план истёк") и инвариант без
`--force` — не описаны. Правка: дополнить §1 и §7.

### M5. `ApplyReport` / `VerifyReport` — JSON не определён

`devinfo-contract.md` §8: "`apply`/`status` не фиксируются — обещание
одно (`--json` для `detect`/`plan`)". `migrate-contract.md` §1.3/§1.4
печатают `ApplyReport` (`written[]`, `skipped[]`, `failed[]`) и
`VerifyReport` (`ok`, `mismatches[]`), но их схемы/`kind` не заданы —
волна «Миграция» выдумает форму. Правка: добавить в `migrate-contract.md`
схемы `ApplyReport`/`VerifyReport` (или явно "только текст").

### M6. G710: `usage_id` не зафиксирован, но `id` в примере devinfo его использует

`devinfo-contract.md` §6: `id: "raw 046d:c24d usage ff00:0000 (transient)"`
— плейсхолдеры; `g710-protocol.md` §3/§8 говорят "NNNN — ещё не
зафиксировано, подтвердить захватом". Правка: в `devinfo-contract.md` §6
пометить пример как "после волны G710 и захвата", а в
`g710-protocol.md` §8 — "до §7 `usage_id` неизвестен, inventory не
матчится".

## LOW

### L1. g710-protocol §9: пути и имена

- "desktop/src/features/keyboard", "gearport-device/src/inventory/..." —
  реальные пути с префиксом `crates/`.
- "`gearport-legacy`: новый крейт" — в `crates/` его нет (есть
  `gearport-qa`); пометить "(предлагается)", чтобы не путать с
  существующим.

### L2. `private_suppressed` в примере devinfo §6

Текст примера: "В этом примере `private_suppressed: true` — скрыто по
умолчанию", но в JSON поле отсутствует. Либо добавить в пример, либо
оставить только в тексте.

### L3. Опечатки/оборванные формулировки (migrate-contract)

- §2.1 "скляры `autostart`, `language`, `brand`" и §4.1 "Скаляры
  контекста" — читать "скалярные поля".
- §4.3 "префикс `sha256`" vs §2.1 "первые 8 символов `sha256`" —
  унифицировать (и пометить, что `serial_hash8` — отладочный, не
  используется в `plan`).
- §2.2/§4.2: `mobile.service_guid` объявлен дважды ("не мигрировать" и
  "Запрещено") — оставить один список.
- `reportrate` (§2.2, §4.2) vs `report_rate` (`devinfo-contract.md`,
  `capabilities`) — выбрать одно написание времени всех документов.

### L4. g710-protocol §8: "`DeviceRoute::RawHid` поддерживается схемой
(`generate.rs`, `manifest.rs`)"

В этом обзоре не проверялось (код не менялся); волне G710 подтвердить
фактом: `rg RawHid crates/gearport-fixture/src`.

## Проверено

- Чтение всех четырёх спецификаций полностью.
- `ls crates/` — `gearport-legacy`/`g710` нет; `ls fixtures/devices` —
  `g710-001` нет; `head fixtures/devices/g502-x-lightspeed-001/
  manifest.json` — `profile_id` с суффиксом `-profile`, `cases` объекты.
- `rg "migrate" crates/gearport-cli/src` — команда `migrate` в CLI не
  найдена; согласуется с обоими контрактами ("код не реализован").

Итог: 3 HIGH, 6 MEDIUM, 4 LOW. Блокирующие для волн: H1-H3 (форматы
`migrate detect` и фикстура G710). Отчёт; комментарии к контрактам не
вносились.