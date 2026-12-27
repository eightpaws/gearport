# 72h-C-w8c: спека границы вендоров (WP0.1)

Дата: 28.12.2026. Ветка: `wave6/w8`. Область: `docs/specs/vendor-modularity.md`
(создан) и `docs/reports/72h-C-w8c.md` (этот отчёт). Код не менялся.

## Что сделано

`docs/specs/vendor-modularity.md` — спека границы вендоров («Logitech и
другие»), без правки кода:

- Раздел 0 — область: ядро (`openlogi-core`, `openlogi-ipc`,
  `openlogi-agent-core`, `openlogi-desktop`, `openlogi-overlay`)
  против вендор-зависимых модулей; три вида вендор-зависимости
  (USB-идентичность, имя-метка, протокол).
- Раздел 1 — карта владения фактами (22 строки): `LOGITECH_VENDOR_ID`
  (`openlogi-device-registry/src/lib.rs:22`), дубль в `gearport-legacy`
  (`src/lib.rs:40`), `DeviceRoute` (Bolt/Unifying/Direct/RawHid,
  `openlogi-core/src/hid/route.rs:42`), `RECEIVERS`/`ReceiverBrand`/
  `ReceiverProtocol` (`openlogi-device-registry/src/receiver.rs`),
  `open_route_channel`/`receiver::detect`, нетестовые фильтры по
  `0x046d` (перечислены с путями и строками), табличный факт: в
  контракте `openlogi-ipc` слова `Vendor` нет.
- Раздел 2 — граница: что вендор-факт и в каком слое живёт.
- Раздел 3 — как новый вендор подключается без правки ядра: четыре
  точки вне ядра (device-registry: модуль идентичности; openlogi-hid:
  транспортная ветка; openlogi-hook: параметр вместо `LOGITECH_VENDOR_ID`
  в `is_logitech`; кэш/агент: пара `vendor_id`/`product_id` как данные).
  Зафиксировано, чего в репозитории сегодня нет (трейт `Vendor`,
  `enum Vendor`, реестр для сторонних вендоров).
- Раздел 4 — риски (7): дубли `LOGITECH_VENDOR_ID` (направление
  переноса в `device-registry`); `is_logitech()` по строке имени;
  жёсткий `0x046d` в нетестовых фильтрах (список мест); тесты фиксируют
  Logi-центричность (`hid_only.rs:129`); 119 файлов содержат `0x046d`
  (в основном тесты/фикстуры); `gearport-legacy` со своим `LOGITECH_VENDOR_ID`;
  Windows-ветка через composite-канал (`transport/windows.rs`).
- Разделы 5-6 — вне спеки и источники (только чтение).

## Чем проверено

- `git grep -n "LOGITECH_VENDOR_ID" -- crates` — объявления/реэкспорты
  сверены с картой фактов.
- `git grep -n "0x046d" -- "crates/**/*.rs"` — 119 файлов.
- `git grep -n "Vendor" -- crates/openlogi-ipc/src` — пусто (контракт
  не содержит вендорного типа).
- Чтение: `receiver.rs`, `route.rs` (`hook`, `transport`, `standalone`,
  `hid_only`, `pairing`, `devices`) — каждая ссылка в спеке открыта
  и сверена.
- Финальное перечитывание `vendor-modularity.md`: 136 строк,
  артефакты набора/факт-ошибки не остались (REAPPEAR из спеки удалён —
  в `openlogi-hid` его нет).
- Сборка/тесты не применялись: код не менялся (0 файлов `*.rs`),
  `cargo-msvc.cmd` в этой задаче не вызывался.

## Коммит

`wave7: vendor-modularity` — этот файл + `docs/specs/vendor-modularity.md`
(2 файла, +197 строк). Без пуша, без мержа.
