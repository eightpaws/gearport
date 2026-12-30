# Отчёт WP3 (wave18/w3): `gearport receiver pair|unpair --dry-run` - печать пакетов без отправки

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w3`, ветка `wave18/w3`
(базовый коммит `7a859b05`).

## Что сделано

### 1. `gearport-device`: видимость `pairing::requests` (отклонение от зоны, 1 строка)

`crates/gearport-device/src/pairing.rs`: `pub(crate) mod requests;` ->
`pub mod requests;` (+ 3 строки комментария о владельце байтов). Причина:
энкадеры `ReceiverRequest`/`EncodedRequest`/`RequestPayload` - единый
владелец байтов регистров ресивера (волна 16, `c92e80d2`), а задача
требует печатать пакеты **через них**; без публичного экспорта CLI не
может их достичь. Изменение чисто аддитивное (видимость модуля),
поведение не меняется; `gearport-hid` реэкспортирует `gearport_device::*`,
так что путь `gearport_hid::pairing::requests::ReceiverRequest` доступен.

### 2. `gearport-cli/src/cmd/receiver.rs`: Подкоманды `pair` и `unpair`

- `ReceiverCmd` дополнен вариантами `Pair(PairArgs)` и `Unpair(UnpairArgs)`;
  `ReceiverCmd::run` больше не требует `input_monitoring::request()` для
  всех веток - macOS-запрос остаётся только в `Slots` (единственное
  открытие устройства), dry-run'ы не открывают ничего.
- Семья ресивера - обязательный позиционный аргумент (`bolt`/`unifying`,
  `clap::ValueEnum`), а не флаги: парсер требует его сам; две булевы
  кнопки в структуре и не друг с другом конфликтуют, и
  `clippy::struct_excessive_bools` не дружит с таким API.
- `receiver pair bolt --dry-run --address <12 hex> [--json]`: печатает
  4 пакета Bolt-потока - `BoltDiscoveryStart` (0xC0), `BoltPair` (0xC1,
  адрес + auth=0 + entropy=10), `BoltCancel` (0xC1),
  `BoltDiscoveryStop` (0xC0). `receiver pair unifying --dry-run`:
  `UnifyingLockOpen` + `UnifyingLockClose` (0xB2).
- `receiver unpair bolt --dry-run --slot N`: один пакет - `BoltUnpair`
  (0xC1) или `UnifyingUnpair` (0xB2); слот проверяется `1..=MAX_SLOTS`
  (из `gearport_device::slots`, 6 для Bolt).
- `--dry-run` обязателен: без флага команды отказывают с сообщением
  («живой» путь - задача агента); это контракт «пакеты - только печать».
- Байты берутся **только** из `ReceiverRequest::encode()`
  (`gearport-device`), адрес разбирается из 12 hex-цифр (допустимы `:`/
  пробелы как разделители). Вывод: таблица (`0xc1 long: 03 03 ...  - note`)
  или `--json` (`{"schema_version":1,"action":"pair","family":"bolt",
  "dry_run":true,"packets":[...]}`).
- Ни один путь не открывает устройство: регистрация идёт только через
  `slots`-ветку (без изменений).

### 3. `cmd.rs` (2 строки)

Обновлён doc-комментарий варианта `Receiver` - без функциональных
изменений диспетча.

## Что НЕ делал (по ограничениям задачи)

- `devices.rs` не тронут.
- Не реализован живой `pair`/`unpair` (отправка в устройство): сессия
  живёт в `gearport-agent-core`/`gearport-hid::pairing::run_pairing`/
  `unpair`; CLI в этой волне - только предпросмотр пакетов.
- Отклонение от зоны - одна строка (`pairing.rs` в `gearport-device`),
  обоснована выше; без неё задача нерешаема (энкадеры `pub(crate)`).

## Проверка (`D:\work\gearport\cargo-msvc.cmd`, MSVC stable)

1. `cargo-msvc.cmd test -p gearport-cli` - 299 passed, 0 failed (+11 новых
   тестов: парсинг `pair`/`unpair` с ценностью семьи/`--dry-run`/`--json`/
   `--address`; обязательность семьи - ошибка парсинга; отказ без
   `--dry-run`; `FamilyArg` -> `ReceiverFamily`; последовательность
   регистров Bolt (0xc0/0xc1/0xc1/0xc0) и Unifying (0xb2/0xb2); `unpair` -
   один пакет по семье; слот вне `MAX_SLOTS` - отказ; проекция пакета -
   `register`/`width`/`payload` + JSON-документ).
2. Живой прогон (`gearport receiver ...`, устройство не открывается):
   - `receiver pair bolt --dry-run --address de:ad:be:ef:01:02` ->
     4 пакета (`0xc0 1e 01 00`, `0xc1 01 00 de ad be ef 01 02 00 0a ...`,
     `0xc1 02 00 ...`, `0xc0 1e 02 00`);
   - `receiver pair unifying --dry-run` -> `0xb2 01 00 1e`, `0xb2 02 00 00`;
   - `receiver unpair bolt --dry-run --slot 3` -> `0xc1 03 03 00 ...`;
   - `receiver unpair unifying --dry-run --slot 2 --json` ->
     `{"schema_version":1,"action":"unpair","family":"unifying",
     "dry_run":true,"packets":[{"note":"remove slot","register":"0xb2",
     "width":"short","payload":"03 02 00"}]}`;
   - `receiver pair` без семьи -> `error: the following required arguments
     were not provided: <FAMILY>`, код 2.
3. `cargo-msvc.cmd clippy -p gearport-cli -p gearport-device --all-targets`
   - в зоне задачи (receiver.rs, pairing.rs) замечаний нет;
   предшествующий клиппи-борг воркспейса (`expect()` в `devices.rs` и
   проч.) - вне зоны, не тронут.

## Коммит

`wave18: receiver-pair-dry`.

Зона: `crates/gearport-cli/src/cmd/receiver.rs` (+`cmd.rs`, 2 строки),
`crates/gearport-device/src/pairing.rs` (1 строка видимости + комментарии).
Прочие крейты не тронуты.