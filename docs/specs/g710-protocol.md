# G710+ (046D:C24D): протокол, отчёты, фикстура

Статус: черновик WP5, написан по LGS 9.04 (9.04.49, `LCore.exe`), по коду
`openlogi-hidpp`/`openlogi-device-registry` и по внешним драйверам
(`Wattos/logitech-g710-linux-driver`, `jk8978/logitech-g710-macos`). Живого
G710+ в момент написания не было: capture-план в § 7 обязателен перед
реализацией. Команды, не подтверждённые захватом, помечены «[гипотеза]».

## 1. Идентичность

| Поле | Значение | Источник |
|---|---|---|
| VID | `0x046d` | LGS `Resources/G710/Manifest/Device_Manifest.xml` |
| PID | `0xc24d` | там же (`<usbprobe><pid>0xc24d</pid>`); jk8978; kernelthread |
| Транспорт | USB, проводной, ресивера нет | LGS; jk8978 |
| Модель | `Logitech.Gaming.Keyboard.G710` | `Device_Manifest.xml` |
| Класс | сырой (raw) HID, vendor-протокол LGS, **не** HID++ 2.0 | вывод: LGS-манифест не содержит HID++ фич; драйверы работают вне `hid-lg*` |

Важно: G710+ — это не «HID++ 1.0» и не «HID++ 2.0». LGS 9.04 общается с ним
через сырые HID-репорты приватного usage page `0xFF00`. В HUB G710 не
поддерживается; LGS — единственный вендорский клиент.

## 2. Состав и идентификатор в реестре/приложении LGS

- В `HKCU\Software\Logitech\Logitech Gaming Software\Log\G710Device` —
  ключ устройства LGS (в LGS-логе он же отвечает за его модуль).
- `HKCU\Software\Logitech\Logitech Gaming Software` напрямую хранит только
  `Analytics`, `AnalyticsFirstTime`, `maxUpscaleResolution`, `Log\*`
  (включённые опции апплетов, `enabled=false` в этой сборке). Профили G710
  в реестр не пишутся - они живут в поддержке LGS, не в HKCU.
- Иконка и SVG-раскладки: `Resources/G710/Images/` (INTL, JPN, KOR, DEU,
  FRA, ITA, CHT - это раскладки клавиатуры, не протокол).

## 3. Структура USB-устройства (по jk8978, подтверждено LGS-манифестом)

G710+ отдаёт два HID-интерфейса:

1. Стандартная 6KRO boot-клавиатура (65-байтный report descriptor).
2. Второй интерфейс, 149-байтный descriptor:
   - report ID 1 - NKRO-клавиатура,
   - report ID 2 - Consumer page (мультимедиа),
   - report ID 3-9 - vendor page `0xFF00` (G-клавиши, M-клавиши, LED, подсветка).

Ключевой факт из LGS-манифеста: `<hidprobe><usagepage>0xff00</usagepage>
<pid>0xc24d</pid></hidprobe>` - LGS ищет устройство именно по этой
комбинации, так что наш inventory должен матчить её так же, как для G600
(`matches_g600(0xff80, 0x0080)`); для G710 - `matches_g710(0xff00, …)`.

## 4. G-клавиши G1-G6

По `Device_Manifest.xml` (LGS):

- Каждый G1-G6 — кнопка с `ID="G"`; дефолтный `COMMAND` = `F1..F6`
  (`<usagedata id="1|2|…|6" usagedata="0x003a|0x003b|…"/>` - это клавиши F1-F6
  в USB usage).
- `DEVICE_TYPEAlmostForbiddenControl` (`LedIdentification`) - G710 ведёт
  себя как «почти G710» в LED-меню (см. § 6).
- `MESC_GKEY` - класс LED-эффекта для G-кнопок.

По jk8978:

- События G/M идут во **input report ID 3** (4 байта): `KEY_MACRO1-6` для
  G1-G6, `KEY_MACRO_PRESET1-3` для M1-M3, `KEY_MACRO_RECORD_START`.
- Прошивка по умолчанию **зеркалит G-клавиши в цифрового ряда `1-6`**.
  Зеркалирование отключается одним **feature report 9** из 13 нулевых
  байтов.
- Маппинг G-клавиш - **feature report 9, 2 байта на клавишу** (на G510 был
  1 байт - не копировать).
- M-клавиши аппаратно работают как модификаторы слоёв: G-клавиши покрывают
  6 клавиш x 3 режима = 18 назначений.

В LGS G-клавиши назначаются программно (LogitechGkey API /
`GkeyAPI`), то есть переключение слоёв M1-M3 срабатывает на стороне
клавиатуры, а LGS лишь показывает состояние. [гипотеза] Встроенной
памяти макросов у G710+ нет; макросы - на стороне LGS/драйвера.

## 5. M1-M3 (слои профилей)

- Физически: три переключателя-модификатора; флаг состояния читается из
  репорта 3 (`KEY_MACRO_PRESET1-3`) и из LED-рефорта 6.
- В `Device_Manifest.xml`: `hotspot type="shift" id="1|2|3"` - M1-M3
  объявлены как shift-хотспоты с `MSTATE=1..3`.
- Issue #2729 (потеря цвета M1-M3 при переключении - план, § 3): должна
  корректно переключать не только слой, но и подсветку слоёв; в LGS
  состояние LED работает, но при переключении режима LGS обновляет LEDs
  на своей стороне - у нас будет то же поведение на сырых репортах, если
  не переписывать LED-кэш при смене состояния (см. § 6, баг GET_REPORT).

## 6. Подсветка и игровой режим

Из jk8978 (Linux-модуль) и K900/g710:

- **Feature 6** - LED M1-M3 и M-R (record): `report->field[0]->value[0] =
  leds << 4`.
- **Feature 8** - подсветка: `GET_REPORT` **всегда возвращает значения по
  умолчанию**, игнорируя `SET_REPORT`. Обход: вести кэш яркости в драйвере
  (и у нас в профиле). `HID_QUIRK_NOGET` обязателен - у клавиатуры
  некорректный `GET_REPORT`, таймауты.
- **Feature 9** - G-клавиши маппинг (2 байта/клавиша), 13 нулевых байт -
  выкл. зеркаление цифрового ряда.
- Игровой режим: вhid-lg-g15 патч - состояние игрового режима читается
  репорт-опросом `0x0305` (`0x05 [game mode] 0x19 0x49 0x51 0xff 0xff 0xff`
  по README K900/g710) - это Windows-путь ([гипотеза], подтвердить
  захватом). На Linux-стороне игровой режим - просто отключение
  Win-клавиша на уровне драйвера.

## 7. План снятия USBPcap (USBPcapCMD)

USBPcap установлен: `C:\Program Files\USBPcap\USBPcapCMD.exe` (не в PATH).

```bat
:: 1. Список адаптеров
"C:\Program Files\USBPcap\USBPcapCMD.exe" --devices

:: 2. Захват на нужном адаптере (подставить \\.\USBPcapN из пункта 1)
"C:\Program Files\USBPcap\USBPcapCMD.exe" -d \\.\USBPcapN -o g710-capture.pcap

:: 3. Останов: Ctrl+C
```

Сценарий захвата (после зафиксированного DUT - живой G710+):

1. Захват: подключение G710+, нажатие G1..G6 (с зеркалением и без),
   M1-M3 (каждый), смена подсветки (яркость вверх/вниз), включение
   игрового режима, сохранение профиля LGS.
2. Парсинг: `tshark` / Wireshark, фильтр по USB; вытащить report ID 3
   (события) и 6/8/9 (LED/подсветка/маппинг) и сверить с § 4-6.
3. Оригинальный LGS-захват параллелит наш - доказать, что our
   `gearport-legacy` пишет те же байты, что и LGS 9.04.

## 8. Формат фикстуры `fixtures/devices/g710-001`

Как и остальные - каталог с `manifest.json`, `profile.json`, `cases/`.
Схема `openlogi-fixture` уже поддерживает `DeviceRoute::RawHid`
(`generate.rs`, `manifest.rs`), поэтому фикстура объявляется через
результат `generate`/`manifest`:

```json
{
  "schema_version": 1,
  "id": "g710-001",
  "profile_id": "g710-001",
  "cases": ["feature-table", "report-events", ...],
  "identity_ledger": [{ "principal": "RawHidRouteIdentity", "kind": "RawHidRouteIdentity", "kind_value": "g710-001" }]
}
```

`RawHid`-роут содержит `vendor_id: 0x046d`, `product_id: 0xc24d`,
`usage_page: 0xff00`, `usage_id: <подтвердить захватом>`. Ограничение
корпуса (`fixtures/README.md`): профиль `RawHid` corpus replay
пока отвергает - `g710-001` остаётся standalone-фикстурой до поддержки
raw-HID в реплее.

## 9. Интеграция (задел, код не меняем)

- `openlogi-device-registry`: новый модуль по образцу `g600.rs` —
  `matches_g710(vendor, pid, usage_page, usage_id)` + `G710_NAME`,
  `G710_DRIVER_ID`; `lib.rs` — `pub mod g710;`.
- `openlogi-device/src/inventory/standalone.rs`: ветка как у G600,
  игнорировать стандартные 0x0001/0x0006 коллекции.
- `gearport-legacy`: новый крейт — сырые репорты G710 (репорт 3
  события, 6/8/9 запись), кэш подсветки; команды только после § 7.
- `desktop/src/features/keyboard`: зрелище по образцу G710.

## 10. Проверки

- `cargo check -p openlogi-device-registry` после изменения реестра (какой
  минимальный).
- Реплей фикстуры: `cargo test -p openlogi-fixture g710` (после добавления).
- Реестр: `openlogi diag` на живом G710+ — inventory должен показать
  `G710` с `usage_page 0xff00`.

## 11. Источники

- `C:\Program Files\Logitech Gaming Software\Resources\G710\Manifest\Device_Manifest.xml`
  (LGS 9.04.49, `LCore.exe`)
- `C:\Program Files\Logitech Gaming Software\SDK\G-key\x64\LogitechGkey.dll`
- `https://github.com/Wattos/logitech-g710-linux-driver`
- `https://github.com/jk8978/logitech-g710-macos`
- kernelthread: `Add support for the Logitech G710/G710+ (046d:c24d) …
  hid-lg-g15`
- Внутренние: `docs/GEARPORT-CODE-MAP.md` (строки 25, 97, 98),
  `fixtures/README.md`, `crates/openlogi-fixture/src/generate.rs`,
  `crates/openlogi-device/src/inventory/standalone.rs`.