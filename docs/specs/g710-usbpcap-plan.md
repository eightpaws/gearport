# G710+ (046d:c24d): протокол захвата USBPcap

Статус: WP5, 28.12.2026. Ветка `wave6/w6`,
worktree `D:\work\gearport-wt\w6`.

Цель: единый исполняемый протокол снятия USB-трафика G710+
(046d:c24d) через USBPcapCMD - какие команды запускать, что
нажимать в LGS 9.04, как сохранять и размечать логи, когда
захват считать закрытым. Закрывает «Открытые точки»
(`g710-hidpp10-ids.md` § 9) и уточняет § 5 спека; код не
меняется.

Связанные документы:

- `docs/specs/g710-protocol.md` § 3-7 (идентичность, репорты,
  план захвата);
- `docs/specs/g710-hidpp10-ids.md` § 1-2 (реестр ID/репортов),
  § 5 (чек-лист), § 9 (открытые точки);
- `docs/reports/g710-spec-review.md` (проверка спеков);
- `docs/reports/72h-B-w5.md` (факты установки LGS/USBPcap);
- `tools/lgs_probe.py`, `tools/ghub_probe.py` (диапазоны,
  не протокол захвата).

## 0. Факты окружения (проверено 28.12.2026 на этом ПК)

Проверено `USBPcapCMD.exe --help`, `sc query USBPcap`, реестр,
`Get-PnpDevice` (только чтение):

| Факт | Значение |
|---|---|
| USBPcapCMD | `C:\Program Files\USBPcap\USBPcapCMD.exe`, версия 1.5.4.0 |
| Драйвер | `USBPcap` (KERNEL_DRIVER), в момент проверки `STOPPED` - так и должно быть: загружается при первом `-d`-запуске |
| G710+ в реестре | `HKLM\SYSTEM\CurrentControlSet\Enum\USB\VID_046D&PID_C24D\6&2f985c08&0&10`, `HardwareID = USB\VID_046D&PID_C24D&REV_8001`; сейчас **не подключён** (захват ждёт живой DUT) |
| LGS | 9.04.49, `C:\Program Files\Logitech Gaming Software\LCore.exe`; `HKCU\...\Log\G710Device` -> `enabled=false` (модуль G710 в этой сборке LGS выключен - см. `g710-hidpp10-ids.md` § 4) |
| Python | 3.14.9 (системный) |
| Терминал для захвата | **обязательно elevated (администратор)** - USBPcap открывает `\\.\USBPcapN` и управляет драйвером |

Поправка к `g710-hidpp10-ids.md` § 5 и `g710-protocol.md` § 7:
в USBPcapCMD 1.5.4.0 `--devices` **не перечисляет** адаптеры -
это фильтр по списку адресов (проверено: запуск `--devices` без
аргумента даёт `option requires an argument -- devices`).
Способы выбрать адаптер - в § 1.

## 1. Выбор адаптера USBPcap

USBPcap заводит дочернее `USBPcapN` на каждый USB-роут-хаб;
`USBPcapCMD -d \\.\USBPcapN` работает только по имени этого
устройства. Порядок выбора (всё - из elevated-терминала):

1. Убедиться, что драйвер установлен: `sc query USBPcap`
   (ожидаем `SERVICE_NAME: USBPcap`).
2. Выбрать порт, в который воткнут G710+. Если DUT уже
   подключён - `Get-PnpDevice | Where-Object { $_.InstanceId
   -like '*VID_046D*' }` (показывает имя и статус); физический
   порт - `Get-PnpDeviceProperty -InstanceId <ID>
   -KeyName DEVPKEY_LocationPaths` / `DEVPKEY_Parent`.
3. Перечислить USBPcap-фильтры - они появляются после первого
   захвата (драйвер загружается по ходу): `sc query USBPcap`
   (переходит в `RUNNING`), затем `Get-PnpDevice |
   Where-Object { $_.FriendlyName -like '*USBPcap*' }`.
4. Прямой тест кандидатов: `\\.\USBPcap1`, `\\.\USBPcap2`,
   ... - на несуществующем номере USBPcapCMD сразу падает с
   ошибкой открытия; первый, что открылся и ловит трафик
   DUT, - наш.
5. Если на xHCI-портах `-d` не видит DUT - добавить `-I`
   (инициализирует `NonStandardHWIDs`; по `--help` нужен для
   USB 3.0-портов).

Фильтр по адресу/адресам DUT - `--devices <список>`
(значения через запятую; пример из справки - `--devices
1,2,3`), либо `-A` (все устройства выбранного роут-хаба).
Адрес DUT зафиксировать из захвата (`usb.device_address`
в tshark - § 5).

## 2. Точные команды USBPcapCMD

Справка 1.5.4.0 (`--help`):

| Флаг | Значение |
|---|---|
| `-d <device>` / `--device <device>` | `\\.\USBPcapN` |
| `-o <file>` / `--output <file>` | .pcap |
| `-s <len>` / `--snaplen <len>` | длина среза |
| `-b <len>` / `--bufferlen <len>` | внутренний буфер, 4096..134217728 |
| `-A` / `--capture-from-all-devices` | все устройства роут-хаба |
| `--devices <list>` | только адреса из списка |
| `--inject-descriptors` | внедрить дескрипторы уже подключённых устройств в поток |
| `-I` / `--init-non-standard-hwids` | NonStandardHWIDs (USB 3.0) |

Остановка захвата - `Ctrl+C` в том же окне.

### 2.1 Базовый захват (один DUT, один сценарий)

```bat
:: elevated cmd
cd /d D:\work\gearport\captures\g710
"C:\Program Files\USBPcap\USBPcapCMD.exe" -d \\.\USBPcap1 -o g710-capture-20261228T2100.pcap -s 1500 -b 8388608 --inject-descriptors
```

Смысл флагов:

- `-s 1500` - полный кадр (NKRO-репорт ~149 байт), запас на
  обёртки;
- `-b 8388608` - 8 МиБ: длинные серии репортов не дропаются;
- `--inject-descriptors` - обязательно, если DUT **уже
  подключён** к моменту старта: USBPcap иначе не вставит
  дескрипторы (в т.ч. 149-байтный report-дескриптор 2-го
  интерфейса) в начало потока;
- для захвата с нуля (DUT подключается после старта)
  `--inject-descriptors` не нужен.

### 2.2 Захват по адресу/адресам

Определить адреса (из § 1 и `usb.device_address` в tshark),
затем:

```bat
"C:\Program Files\USBPcap\USBPcapCMD.exe" -d \\.\USBPcap1 -o g710-gkeys-20261228T2110.pcap -s 1500 -b 8388608 --devices 3,4 --inject-descriptors
```

`--devices` ограничивает поток адресами из списка (нужный
вариант - только DUT).

### 2.3 «Всё на хабе» (когда адреса неизвестны)

```bat
"C:\Program Files\USBPcap\USBPcapCMD.exe" -d \\.\USBPcap1 -o g710-all-20261228T2120.pcap -s 1500 -b 8388608 -A
```

Локализовать DUT - по `usb.device_address` в разборе
(§ 5), затем повторить с `--devices`.

### 2.4 Проверка связности до захвата

```bat
:: адаптеры - после первого запуска
sc query USBPcap
powershell -Command "Get-PnpDevice | Where-Object { $_.FriendlyName -like '*USBPcap*' } | Select-Object FriendlyName, Status, InstanceId"
:: DUT
powershell -Command "Get-PnpDevice | Where-Object { $_.InstanceId -like '*VID_046D*' } | Select-Object FriendlyName, Status"
```

## 3. Действия в LGS 9.04 (и на клавиатуре)

В LGS 9.04.49 G710-модуль в этой сборке выключен
(`HKCU\...\Log\G710Device enabled=false`): если после
подключения DUT LGS не показывает панель G710 - включить
модуль в настройках LGS (или перезапустить LGS), иначе окно
«Назначения» для G710 недоступно.

Панель G710 (по `Device_Manifest.xml`, `hotspots`):

- `device_view` - изображение клавиатуры;
- `macroassignment_view` - горячие точки G-клавиш
  (`IDR_G710_PULSEGLOW_HOME_GKEY`) и M-кнопок
  (`IDR_G710_PULSEGLOW_HOME_MKEY`);
- `mstate id="1|2|3"` - слои M1-M3;
- `input_tracker_view` - карта нажатий (тепловая карта
  SVG-раскладки).

Дефолтное назначение G1-G6 = F1-F6
(`usagedata 0x003a..0x003f`, `generic_assignment`).

Сценарии - по одному на файл (каждый сценарий = отдельный
`-o`-файл, § 4). Фиксировать в `.notes.md`: время (локальное),
действие, ожидаемый репорт/фича.

### Сценарий A. Дескрипторы и идентичность

1. DUT **отключён**.
2. Запуск захвата (§ 2.1), затем подключить G710+ в этот порт.
3. Ожидать в потоке: дескрипторы устройства/конфигурации,
   два интерфейса, 149-байтный report-дескриптор 2-го
   интерфейса (usage page 0xff00), `usb.device_address`.
   Закрыть строки 5-8 § 1 `g710-hidpp10-ids.md`.

### Сценарий B. События G-клавиш (репорт 3)

Нажатия на DUT (по одному, с паузами):

1. G1..G6 - каждое один раз (дефолт: зеркало F1-F6 -
   нажатия F1..F6 тоже попадут в лог);
2. G1..G6 с зажатой M-клавишей (комбинация слоёв);
3. Если ловится `KEY_MACRO_RECORD_START` (запись макроса) -
   пометить.

Ожидать: `report 3`, 4 байта (`KEY_MACRO1-6`,
`KEY_MACRO_PRESET1-3`). Закрыть строку 3 § 2
`g710-hidpp10-ids.md`.

### Сценарий C. Слои M1-M3

1. M1 -> M2 -> M3 (кнопки на DUT; в LGS - mstate
   `IDR_G710_MKEY_ACTIVE`);
2. С зажатой M-клавишей - G-клавиши этого слоя;
3. Переключение слоёв - наблюдение подсветки слоёв (issue
   #2729: LGS обновляет LEDs на своей стороне).

Ожидать: `report 3` (`KEY_MACRO_PRESET1-3`) + `feature 6`
(LED) на смену слоя. Закрыть строки 4-5 § 2.

### Сценарий D. Подсветка (feature 6/8)

1. Яркость вверх/вниз (клавиатура/меню LGS);
2. Переключение слоёв M1-M3 и наблюдение LED.

Ожидать: `feature 8` (яркость) - проверить баг jk8978/K900:
`GET_REPORT` всегда отдаёт дефолт; `feature 6` (LED
`leds << 4`). Закрыть строки 4-5 § 2.

### Сценарий E. Маппинг G-клавиш (feature 9)

1. В LGS (если панель G710 доступна): переназначить G1
   (правый клик - `context_button`);
2. Сохранить профиль;
3. Отключить/включить зеркаление 1-6 (13 x 0x00).

Ожидать: `feature 9`, 2 байта/клавишу. Закрыть строку 6 § 2.

### Сценарий F. Игровой режим (`0x0305`)

1. Найти игровой режим для G710 в UI LGS 9.04 (в
   `LCore.exe` 9.04.49 присутствует строка `gameMode`;
   в `Device_Manifest.xml` G710 пункта нет - путь меню
   проверить в рантайме, пометить [UI-поиск]);
2. Включить игровой режим по Windows-пути (K900/g710);
3. Ожидать: `0x0305`-репорт
   `05 [game mode] 19 49 51 ff ff ff` (7 байт).

Если в UI LGS 9.04 переключателя нет - зафиксировать
«в UI не найдено» и закрыть строку 7 как «требует
захвата на живом DUT».

### Сценарий G. Сравнение с LGS (контроль байт-в-байт)

Тот же DUT, параллельный захват «LGS 9.04» и наш
`gearport-legacy` (только чтение): доказать, что LGS и наши
репорты совпадают (§ 5, сценарий 6 `g710-hidpp10-ids.md`).

## 4. Формат сохранения и разметка логов

Каталог артефактов - вне Git: `D:\work\gearport\captures\g710\`
(pcap-файлы не коммитим). Раскладка:

```
D:\work\gearport\captures\g710\<ГГГГММДД-ЧЧММ>\
  meta.json                 <- одна сессия
  g710-01-descriptors-20261228T2100.pcap
  g710-01-descriptors-20261228T2100.notes.md
  g710-02-gkeys-20261228T2110.pcap
  g710-02-gkeys-20261228T2110.notes.md
  ...
```

Правила:

- Имя файла: `g710-NN-<сценарий>-<ГГГГММДД-ТЧЧМ>.pcap`,
  только `[a-z0-9-]`, без пробелов;
- Одна сессия = один `meta.json` + по файлу на сценарий;
- `.notes.md` - таблица действий: `| время | действие |
  ожидаемый репорт/фича | подтверждено (да/нет) |
  комментарий |`;
- `meta.json`: дата (локальная и UTC), ОС, версия LGS
  (9.04.49), версия USBPcapCMD (1.5.4.0), адаптер
  (`\\.\USBPcapN`), флаги (`--inject-descriptors` да/нет),
  DUT (`VID_046D`, `PID_C24D`, `REV_8001`, серийный,
  `usb.device_address`), оператор.

## 5. Разбор и извлечение

`usb.device_address` / `usb.vendor_id` / `usb.product_id` -
поля USB-дескриптора в tshark (проверить на живом DUT; поля
имена могут отличаться в версиях). Фильтры (Wireshark/tshark;
если tshark нет - поставить или разбирать в Wireshark GUI):

```
usb.device_address == <N>
usb.vendor_id == 0x046d && usb.product_id == 0xc24d
usb.capdata && usb.device_address == <N>
```

Извлечение репортов (по байтам, не по имени поля):

| Что | Где искать |
|---|---|
| Дескрипторы | пакеты на старте захвата (или `--inject-descriptors`) |
| `report 3` (события G/M) | IN-репорт 2-го интерфейса, 4 байта данных (`KEY_MACRO*`) |
| `feature 6` (LED) | `wValue = 0x0306` (`0x03 << 8` + `0x06`); `bRequest` = 0x01 (GET_REPORT) / 0x09 (SET_REPORT) |
| `feature 8` (яркость) | `wValue = 0x0308`; проверить «всегда дефолт» |
| `feature 9` (маппинг) | `wValue = 0x0309`, 2 байта/клавишу |
| `0x0305` (игра) | репорт-опрос 7 байт: `05 [game mode] 19 49 51 ff ff ff` |

Контроль против LGS: сценарий G (§ 3) - байт-в-байт наших
`gearport-legacy` против LGS-захвата.

## 6. Чек-лист захвата (всё по порядку, до старта)

- [ ] DUT: живой G710+ (046d:c24d); в реестре
      `VID_046D&PID_C24D...REV_8001` - `Get-PnpDevice`
- [ ] Терминал **администратор** (USBPcap - драйвер)
- [ ] `sc query USBPcap` - сервис установлен
- [ ] Выбран порт DUT (§ 1, п.2) и адаптер `\\.\USBPcapN`
      (§ 1, п.3-4)
- [ ] (опц.) `-I` при xHCI/USB3-портах
- [ ] Каталог `D:\work\gearport\captures\g710\<сессия>\` создан
- [ ] Сценарий A: дескрипторы (DUT подключается после старта
      захвата)
- [ ] Сценарий B: G1-G6 (обычные, с M-слоями)
- [ ] Сценарий C: M1-M3 (слои + подсветка слоёв)
- [ ] Сценарий D: яркость (feature 6/8, баг «всегда дефолт»)
- [ ] Сценарий E: маппинг G-клавиш (feature 9) + зеркаление
      (13 x 0x00)
- [ ] Сценарий F: игровой режим (0x0305)
- [ ] Сценарий G: сравнение LGS против нас
- [ ] По каждому сценарию: `.pcap` + `.notes.md` заполнены
      (время, действие, подтверждено)
- [ ] `meta.json` сессии заполнен
- [ ] Строки 3-8 `g710-hidpp10-ids.md` § 1-2 закрыты
      (значение из захвата вписано)

## 7. Критерии приёмки

Живой прогон закрывает:

1. `usage_id` 2-го интерфейса (строка 8 § 1
   `g710-hidpp10-ids.md`);
2. Формат `report 3` (строка 3 § 2);
3. Поведение `feature 6/8/9` (строки 4-6 § 2);
4. Валидность `0x0305` (строка 7 § 2);
5. Зеркалирование 1-6 и его отключение (строка 6 § 2);
6. Байт-в-байт совпадение LGS и `gearport-legacy` (сценарий G).

## 8. Источники

- `C:\Program Files\USBPcap\USBPcapCMD.exe` (1.5.4.0,
  `--help`);
- `C:\Program Files\Logitech Gaming Software\LCore.exe`
  (9.04.49);
- `C:\Program Files\Logitech Gaming Software\Resources\G710\
  Manifest\Device_Manifest.xml`;
- `C:\Program Files\Logitech Gaming Software\Drivers\
  LGJoyHid\`;
- `HKLM\SYSTEM\CurrentControlSet\Enum\USB\VID_046D&PID_C24D`;
- `https://github.com/Wattos/logitech-g710-linux-driver`;
- `https://github.com/jk8978/logitech-g710-macos`;
- K900/g710 README (игровой режим, `0x0305`);
- Внутренние: `docs/specs/g710-protocol.md`,
  `docs/specs/g710-hidpp10-ids.md`,
  `docs/reports/g710-spec-review.md`,
  `docs/reports/72h-B-w5.md`, `tools/lgs_probe.py`.