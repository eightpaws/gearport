# G710+ (046D:C24D): реестр ID - «HID++ 1.0»/сырой LGS-протокол

Статус: WP5 (блок C), 28.12.2026. Ветка `wave3/w6`,
worktree `D:\work\gearport-wt\w6`.

Цель: единый реестр всех ID устройства G710+ (identity +
репорты + LGS-фичи) с направлением (get/set/event), размером и
статусом подтверждения, чтобы `gearport-device-registry` и
`gearport-legacy` не выдумывали байты. Источники:
`docs/specs/g710-protocol.md` (WP5-черновик), код
`gearport-hidpp`/`gearport-device-registry`, LGS 9.04.49 на диске
(`C:\Program Files\Logitech Gaming Software`:
`Resources\G710\Manifest\Device_Manifest.xml`,
`SDK\G-key\{x86,x64}\LogitechGkey.dll`, `Drivers\LGJoyHid\`), внешние
драйверы (Wattos/logitech-g710-linux-driver, jk8978/logitech-g710-macos,
K900/g710). Живого G710+ при написании не было: неподтверждённые
захватом пункты помечены «[гипотеза]».

## 0. Главный факт: G710+ не отвечает на HID++

- LGS-манифест содержит `hid_probe usagepage="0xff00" pid="0xc24d"
  vid="0x046d"/` и ни одного HID++-идентификатора фич.
- G710+ - сырой HID: два USB-интерфейса (проверено
  `crates/gearport-device/src/inventory/hid_only.rs`: 0xc24d уже
  учитывается в `hid_only_products`), второй - 149-байтный
  report-дескриптор с NKRO (report 1), Consumer (report 2) и
  vendor-репорты 3-9 (usage page `0xff00`).
- В `gearport-hidpp` нет фичи, по которой G710+ мог бы ответить:
  ветка «HID++1.0» там существует (`protocol.rs`, старые
  ресиверы), но G-клавиатуры LGS-эпохи говорят сырыми LGS-репортами.
  Поэтому «реестр HID++ 1.0 для G710+» значит: сырые репорты
  G710+ + явное подтверждение, что ветка HID++ 1.0/2.0 к нему не
  относится.
- g710-protocol.md § 1 фиксирует то же: «не HID++ 1.0 и не 2.0».

## 1. Идентичность USB (для `gearport-device-registry`)

Опорный код: `g600.rs` (`matches_g600(vendor, pid, usage_page,
usage_id)`, `G600_PRODUCT_ID=0xc24a`, `G600_USAGE_PAGE=0xff80`,
`G600_USAGE_ID=0x0080`).

| # | ID | Значение | направление/роль | Статус |
|---|---|---|---|---|
| 1 | VID | `0x046d` | identity | подтверждено LGS-манифестом |
| 2 | PID | `0xc24d` | identity | подтверждено LGS-манифестом; jk8978; `hid_only.rs` (тесты) |
| 3 | Транспорт | USB, проводной, без ресивера | identity | подтверждено LGS; jk8978 |
| 4 | Модель | `Logitech.Gaming.Keyboard.G710` (DEVICE_NAME `Logitech G710+`) | identity | подтверждено `Device_Manifest.xml` |
| 5 | Интерфейс 1 | `0x0001/0x0006` - 6KRO boot-клавиатура | input | [гипотеза] jk8978; подтвердить захватом |
| 6 | Интерфейс 2 | `0x0001/0x0001` - NKRO + consumer + vendor | input/feature | [гипотеза] jk8978; подтвердить захватом |
| 7 | Usage page (2-й интерфейс) | `0xff00` | матчинг LGS | подтверждено `hid_probe` LGS-манифеста |
| 8 | Usage ID (2-й интерфейс) | неизвестен | матчинг | нужен USBPcap (§ 5, чек-лист) |

Вывод для реестра: `matches_g710(vendor, pid, usage_page)` без
`usage_id` - пока это максимум, что подтверждено; `usage_id`
подставлять только после захвата. Образец `g600.rs` включает
`usage_id`, поэтому для G710 он пока ставится в-known-неизвестный
или берётся из захвата.

## 2. Реестр репортов и фич (второй интерфейс, usage page 0xff00)

Направления: E = event (устройство -> хост), G = get (чтение),
S = set (запись).

| # | ID | Что | Направление | Размер | Статус |
|---|---|---|---|---|---|
| 1 | report 1 | NKRO-клавиатура | E (input) | ~8+ байт (дескриптор 149 Б) | [гипотеза] jk8978; LGS, вероятно, не читает |
| 2 | report 2 | Consumer page (мультимедиа) | E (input) | 1-2 байта | [гипотеза] jk8978 |
| 3 | report 3 | G/M события: G1-G6, M1-M3, MR | E (input) | 4 байта (`KEY_MACRO1-6`, `KEY_MACRO_PRESET1-3`, `KEY_MACRO_RECORD_START`) | [гипотеза] jk8978; подтвердить захватом |
| 4 | feature 6 | LED M1-M3 + M-R | G + S | 1+ байт; `value[0] = leds << 4` | [гипотеза] jk8978; проверить битовое поле захватом |
| 5 | feature 8 | Яркость подсветки | G + S | 1+ байт; G всегда возвращает дефолт | [гипотеза] jk8978/K900; обход - кэш яркости, `HID_QUIRK_NOGET` |
| 6 | feature 9 | Маппинг G-клавиш | S (+G?) | 2 байта на клавишу (не 1, как G510); 13 x 0x00 - выкл. зеркалирования | [гипотеза] jk8978; подтвердить захватом |
| 7 | `0x0305`-репорт | Игровой режим (Windows-путь) | E/G [гипотеза] | источник K900/g710 перечисляет 8 токенов `05 [game mode] 19 49 51 ff ff ff`, называя кадр 7-байтовым; `gearport-legacy` выбирает 7 байт `05 [state] 19 49 51 ff ff` | [гипотеза] K900/g710; linux - отключение Win-клавиш на стороне драйвера; обе длины и ширина `0x0305` (8-битный id 5 с самофреймингом против 16-битного) - только захватом |
| 8 | `LogitechGkey.dll` (LGS) | программный доступ к G-клавишам/макросам | - | API, не протокол | присутствует в LGS `SDK\G-key\{x86,x64}\` |
| 9 | `LGHppFrc32/64`, `LGJoy*.dll` | драйверный слой LGS | - | - | присутствуют в `Drivers\LGJoyHid\` |

Детали по ключевым позициям:

- **report 3 (события G/M)** - по jk8978, 4 байта:
  `KEY_MACRO1-6` (G1-G6), `KEY_MACRO_PRESET1-3` (M1-M3),
  `KEY_MACRO_RECORD_START`. Точный битовый формат - захват.
  Конкретные коды `gearport-legacy/src/events.rs` (`0x01..=0x06` ->
  G1-G6, `0x11..=0x13` -> M1-M3, `0x21` -> M-R) - гипотеза крейта,
  ни одной спекой не подтверждена и нигде не зафиксирована;
  g710-spec-review.md (Q3) гипотезировал M как `0x10..0x12`, код
  использует `0x11..0x13` - противоречащие гипотезы, закрывает
  только захват (сценарий 2).
- **feature 6 (LED)** - по jk8978: `leds << 4` в `value[0]`.
  Сдвиг - из драйвера; подтвердить захватом.
- **feature 8 (подсветка)** - по jk8978/K900: G-репорт всегда
  отдаёт дефолты, S игнорируется; обход - кэш в драйвере (у нас в
  профиле). `HID_QUIRK_NOGET` обязателен (таймауты G).
- **feature 9 (маппинг)** - по jk8978: 2 байта на клавишу (у G510
  - 1 байт - не копировать); 13 нулевых байт выключают зеркаление
  G-клавиш в цифровой ряд. По умолчанию зеркаление ВКЛ (прошивка).
- **`0x0305` (игровой режим)** - по K900/g710: `05 [game mode]
  19 49 51 ff ff ff` - строка саморечива: 8 токенов при заявленных
  7 байтах; `gearport-legacy` взял 7 байт `05 [state] 19 49 51 ff ff`,
  8-байтическое чтение и 16-битный `0x0305` не исключены; только
  Windows-сторона LGS. В LGS-манифесте не фигурирует. Подтверждать
  захватом.

## 3. Гипотетическая ветка HID++ 1.0/2.0 - не применима (таблица доказательств)

Проверено: `gearport-hidpp/src/feature/registry.rs` (все ID
известных фич) и `src/protocol.rs`. G710+ не отвечает ни на одну.
Ближайшие конкуренты (только для HUB-устройств, не для G710+):

| Фича | ID | Почему не для G710+ |
|---|---|---|
| `Root` / `FeatureSet` | `0x0000` / `0x0001` | G710 не отвечает на 0x00; проверить `gearport list` на живом |
| `GamingGKeys` | `0x8010` | HUB/Options+ (G913 и новее); G710 вне HUB, LGS-манифест не содержит 0x8010 |
| `GamingMKeys` | `0x8020` | то же |
| `MacroRecord` | `0x8030` | то же |
| `BrightnessControl` | `0x8040` | HUB; для G710 - сырой feature 8 |
| `LedControl` | `0x1300` | HUB; для G710 - сырой feature 6 |
| `AdjustableReportRate` | `0x8060` | HUB, мышь |

В `g600.rs` - тот же принцип: G600 (`0xc24a`, `0xff80/0x0080`) не
HID++, реестр ведёт его как standalone raw-HID по идентичности.

## 4. Что установлено (факты LGS 9.04.49, `C:\Program Files\Logitech Gaming Software`)

Проверено `ls`/`grep`/`reg query` (только чтение):

- `Resources\G710\Manifest\Device_Manifest.xml`:
  `usagepage="0xff00"`, `pid="0xc24d"`, `vid="0x046d"`;
  `model="Logitech.Gaming.Keyboard.G710"`; DEVICE_NAME
  `Logitech G710+` (en-US), `Logicool G710+` (ja-JP).
  G1-G6: дефолтное назначение `F1..F6` (`generic_assignment`),
  правый клик - `context_button`. M1-M3: `mstate id="1|2|3"`
  (слои профилей). Feature-вью: `device_view`,
  `macroassignment_view`, `input_tracker_view` - UI LGS, не
  протокол.
- `SDK\G-key\{x86,x64}\LogitechGkey.dll` - GKey-API (программный
  доступ LGS к G-клавишам); путь LGS, не сырые репорты.
- `Drivers\LGJoyHid\`: `LGHppFrc32.dll`, `LGHppFrc.dll`,
  `LGJoyFrc32/64.dll`, `LGJoyHidFilter/Lo*.sys` - драйверный слой.
- `LU_1\Product.LgsFw.xml` - общий файл LGS, G710-специфики нет.
- `HKCU\Software\Logitech\Logitech Gaming Software\Log\G710Device`:
  `enabled = false` (модуль LGS для G710 в этой сборке выключен).

## 5. Чек-лист захвата USBPcap (обязателен до кода)

USBPcap установлен: `C:\Program Files\USBPcap\USBPcapCMD.exe` (не в
PATH).

```bat
:: 1. Список адаптеров
"C:\Program Files\USBPcap\USBPcapCMD.exe" --devices

:: 2. Захват (адаптер \\.\USBPcapN из пункта 1)
"C:\Program Files\USBPcap\USBPcapCMD.exe" -d \\.\USBPcapN -o g710-capture.pcap

:: 3. Останов: Ctrl+C
```

Сценарии (по одному на точку; фиксировать DUT - живой G710+):

1. **Дескрипторы**: `Get-PnpProperty`/`lsusb` - подтвердить VID/PID,
   usage page, и **usage ID** обоих интерфейсов, размеры
   репорт-дескрипторов (65 Б / 149 Б) - закрыть строки 5-8
   таблицы § 1.
2. **События G/M**: нажатия G1..G6 (с зеркалением 1-6 и без), M1-M3
   по очереди, M-R (record). Ожидать: `report 3`, 4 байта
   (`KEY_MACRO*`). - закрыть строку 3 таблицы § 2.
3. **Подсветка**: яркость вверх/вниз; переключение слоёв M1-M3
   (план #2729: смена слоя должна менять и подсветку - наш
   LED-кэш должен переписываться). Ожидать: `feature 6` (LED),
   `feature 8` (проверить баг: G всегда отдаёт дефолт). - закрыть
   строки 4-5.
4. **Маппинг G-клавиш**: переназначение G-клавиш в LGS (если
   модуль включён), сохранение профиля. Ожидать: `feature 9`,
   2 байта/клавишу; выключение зеркалирования - 13 x 0x00. -
   закрыть строку 6.
5. **Игровой режим**: включить в LGS. Ожидать: `0x0305`-репорт,
   `05 [game mode] 19 49 51 ff ff ff` (Windows-путь). - закрыть
   строку 7.
6. **Сверка с LGS**: параллельный захват (LGS 9.04 и наш
   `gearport-legacy` на одном DUT) - доказать, что наши репорты
   байт-в-байт совпадают с LGS.

Обработка: `tshark`/Wireshark, фильтры `usb.device_address == X`,
`usb.transfer_type == 1|3`; извлечь пакеты с `report 3`,
`feature 6/8/9`, `0x0305`; сверить с § 2 и g710-protocol.md § 4-6.

## 6. Интеграция (план; код не меняем - WP5, документ)

- `gearport-device-registry`: `g710.rs` по образцу `g600.rs` -
  `matches_g710(vendor, pid, usage_page)` (+`usage_id` после
  захвата), `G710_NAME`, `G710_DRIVER_ID`; `lib.rs`: `pub mod g710;`.
- `gearport-device/src/inventory/standalone.rs`: ветка как у G600;
  игнорировать стандартные 0x0001/0x0006 коллекции.
- `gearport-legacy`: новый крейт - сырые репорты (3 события, 6/8/9
  запись), кэш подсветки; команды - только после § 5.
- `desktop/src/features/keyboard`: экран G710 по образцу.
- Фикстура `fixtures/devices/g710-001` - `DeviceRoute::RawHid`
  (`generate.rs`/`manifest.rs`); `usage_id` - из захвата;
  corpus replay для `RawHid` пока отвергает
  (`fixtures/README.md`) - фикстура остаётся standalone.
- Известный пробел: `driver_id: "g710-legacy"` в
  `fixtures/devices/g710-001/profile.json` нигде не зарегистрирован
  (в `gearport-device-registry` нет `g710`/`G710_DRIVER_ID`);
  верификация корпуса driver_id против реестра не сверяет
  (g710-code-review.md, E6). Дозакрыть вместе с модулем реестра выше.

## 7. Проверки

- `cargo check -p gearport-device-registry` (после изменения
  реестра).
- `cargo test -p gearport-fixture g710` (после добавления фикстуры).
- `gearport list` на живом G710+ - inventory должен показать G710 с
  `usage_page 0xff00`.
- Этот документ сверен построчно с `g710-protocol.md`,
  `g600.rs`, `registry.rs`, `hid_only.rs` и LGS-манифестом.

## 8. Источники

> Статус `72h-C-w7b` (28.12.2026, `wave10/w7`): сверено с текущим
> кодом — `g600.rs` (`G600_PRODUCT_ID=0xc24a`, `G600_USAGE_PAGE=0xff80`,
> `G600_USAGE_ID=0x0080`, `matches_g600(vendor, pid, usage_page,
> usage_id)`) и `hid_only.rs` (0xc24d фигурирует только в тестах)
> подтверждают строки 1-2 § 1. Фикстура `fixtures/devices/g710-001`
> уже существует: `cases: []`, `route: raw_hid {vendor_id: 1133,
> product_id: 49741, usage_page: 65280 (0xff00), usage_id: 0}` —
> `usage_id: 0` есть placeholder до USBPcap-захвата (§ 9), не
> подтверждённое значение.

- `C:\Program Files\Logitech Gaming Software\Resources\G710\
  Manifest\Device_Manifest.xml` (LGS 9.04.49, `LCore.exe`)
- `C:\Program Files\Logitech Gaming Software\SDK\G-key\{x86,x64}\
  LogitechGkey.dll`
- `https://github.com/Wattos/logitech-g710-linux-driver`
- `https://github.com/jk8978/logitech-g710-macos`
- K900/g710 README (игровой режим, `0x0305`)
- Внутренние: `docs/specs/g710-protocol.md`,
  `docs/GEARPORT-CODE-MAP.md` (строки 25, 97-98),
  `fixtures/README.md`,
  `crates/gearport-hidpp/src/feature/{registry,gaming_g_keys,
  gaming_m_keys,macro_record}.rs`,
  `crates/gearport-hidpp/src/protocol.rs`,
  `crates/gearport-device-registry/src/g600.rs`,
  `crates/gearport-device/src/inventory/hid_only.rs`.

## 9. Открытые точки (требуют USBPcap до кода)

- `usage_id` 2-го интерфейса (в LGS-манифесте не указан) - строка 8 § 1.
- Валидность `0x0305`-репорта игрового режима (Windows-путь): ширина
  `0x0305` (8-битный id 5 с самофрейминговым payload против 16-битного)
  и длина кадра (7 против 8 байт) - строка 7 § 2.
- Точный формат `report 3` (события G/M) - строка 3 § 2.
- Битовая раскладка `feature 6` (сдвиг `<< 4`) - строка 4 § 2.
- Фактическое поведение `feature 8` G (по jk8978 - всегда
  дефолт; обход через кэш) - строка 5 § 2.
- Зеркалирование 1-6 (по умолчанию ВКЛ) и репорт его отключения
  (13 нулевых байт) - строка 6 § 2.