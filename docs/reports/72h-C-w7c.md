# Отчёт WP1 (72h-C-w7c): спека `docs/specs/legacy-devices.md` - список старых устройств Logitech

Дата: 28.12.2026. Ветка: `wave11/w7`, worktree `D:\work\gearport-wt\w7`.

Зона: `docs/specs/legacy-devices.md`, `docs/reports/72h-C-w7c.md`. Код не
менялся.

## Что сделано

Создан `docs/specs/legacy-devices.md` - справка-спека по «старым»
устройствам Logitech:

1. **Три протокольных пути** (сводная таблица): HID++ 2.0/4.x (полная
   поддержка), HID++ 1.0 (только опознавание + `presumed_for_hidpp10`,
   запись в регистры не выполняется), Raw LGS (не HID++ вообще - G600,
   G710+). Зафиксирован ключевой факт из `g710-hidpp10-ids.md` § 0 и
   `g600.rs`: LGS-устройства не отвечают на HID++ 2.0 по построению.
2. **Список устройств** с реальным статусом в репозитории: G600 (046d:c24a,
   идентичность в `openlogi-device-registry`, репорты не читаются), G710+
   (046d:c24d - `gearport-legacy` декод/энкод + спеки, USB-путь не
   реализован, ждёт USBPcap-капчура), MX Revolution (ресивер 046d:c51a,
   зонд `hidpp10` + тест `Performance MX`), G15/G13/G510/G510X/G35/G25/G19
   и G700 (записей в реестре нет - помечено явно), каталог принятых
   ресиверов из `RECEIVERS`.
3. **Требования для HID++ 1.0**: что уже есть (`protocol::v10` -
   `MessageHeader`/`Short`/`Long`, `Hidpp10Error`, `read_long_register`,
   `probe_hidpp10` через регистры 0x0D/0x07 по образцу Solaar), что
   не сделано и намеренно не делается без отдельного решения и захвата.
4. **Приоритеты**: (1) G710+ USB-путь / USBPcap-капчур (issue #951),
   (2) G600 чтение профилей, (3) гарнитуры и прочие G-серии - не трогать,
   (4) 1.0 - только хостовые кнопки.
5. **Раздел «Не делать»**: не дописывать виртуальные ветки 1.0/G-серий под
   неподтверждённые имена; не путать 1.0 и 2.0 в JSON-контракте
   (`devinfo-contract.md`: `wpid: null` для `hidpp10`); не дублировать
   реестр ID.

Все утверждения сверены с деревом (источники в `GEARPORT-CODE-MAP.md`,
`receiver-slots.md`, `lgs-settings-sample.md`, `g710-*.md`); кандидаты,
не подтверждённые кодом, помечены `[гипотеза]`.

## Чем проверено

- Факт-чек по дереву: `openlogi-device-registry/src/{g600,receiver,headset,
  keypad,litra}.rs` (идентичности реестра), `openlogi-device/src/
  inventory/{features,hid_only,standalone,probe/direct}.rs` (`probe_hidpp10`,
  `is_hidpp10` rejection #2161), `openlogi-hidpp/src/protocol/v10.rs`,
  `openlogi-core/src/device.rs` (`presumed_for_hidpp10`),
  `gearport-legacy/src/lib.rs`, `fixtures/devices/g710-001`.
- Сборка/тесты не запускались: изменение только в `docs/` (код не
  менялся); полная сборка через `D:\work\gearport\cargo-msvc.cmd` не
  требовалась.

## Коммит

`wave11: legacy-devices-spec` - `docs/specs/legacy-devices.md` +
`docs/reports/72h-C-w7c.md`.