# WP5: проверка спецификации G710+ - отчёт

Дата: 28.12.2026. Worktree D:\work\gearport-wt\w7, ветка wave2/w7.
Задача: сверить docs/specs/g710-protocol.md с кодом (gearport-hidpp 1.0,
gearport-device-registry/src/g600.rs, gearport-fixture) и установленным
LGS 9.04 (C:\Program Files\Logitech Gaming Software). Код не менялся.

## Источники сверки

1. Реальный C:\Program Files\Logitech Gaming Software\Resources\G710\Manifest\Device_Manifest.xml
   (6861 байт, прочитан полностью; содержит ровно три hex-токена:
   0xff00, 0xc24d, 0x046d).
2. Реестр HKCU\Software\Logitech\Logitech Gaming Software (ключи стиля G600
   существуют; Log\G710Device - параметр enabled=REG_SZ "false"; значения
   "form"/"display_applet" в реестре не найдены - см. примечание к источнику
   в E11).
3. C:\Program Files\USBPcap\USBPcapCMD.exe - установлен.
4. C:\Program Files\Logitech Gaming Software\SDK\G-key\x64\LogitechGkey.dll - на месте.
5. crates/gearport-device-registry/src/g600.rs - сигнатура matches_g600
   (vendor_id, product_id, usage_page, usage_id).
6. В gearport-hidpp и в реестре нет ничего G710-шного - G710+ не является
   HID++-устройством, что согласуется с § 1 спеки.

## Подтверждённые факты спеки

- Модель в манифесте: Logitech.Gaming.Keyboard.G710.
- тег <hid_probe usagepage="0xff00" pid="0xc24d" vid="0x046d"/>.
- В манифесте нет ни <features>, ни стандартных контролов - G710+ не
  описан как HID++-устройство.
- F1..F6 заданы через <generic_assignment name="F1"><keystroke>...<key
  value="F1"/> (в спеке — F1..G6 = F1..F6 по умолчанию - верно).
- 0x8112 не использован как рабочая команда спекой.
- Pуть и реестровые ключи § 2 соответствуют установленному LGS.

## Ошибки в спеке

E1. § 1 и § 3 - цитата <usbprobe><pid>0xc24d</pid></usbprobe> и
    <hidprobe><usagepage>0xff00</usagepage><pid>0xc24d</pid></hidprobe>
    не соответствуют манифесту. Реально это один тег
    <hid_probe usagepage="0xff00" pid="0xc24d" vid="0x046d"/> (атрибуты,
    не вложенные элементы).

E2. § 4 - <usagedata id="1|2|...|6" usagedata="0x003a|0x003b|..."/>:
    такого тега в манифесте нет. Реально F1..F6 заданы через
    generic_assignment/keystroke; сами значения 0x3a..0x3f = F1..F6
    соответствуют USB HID Usage Tables, но источник в спеке неверен.

E3. § 4 - <DEVICE_TYPEAlmostForbiddenControl ...> и <LedIdentification/>,
    а также "MESC_GKEY": ни один из этих идентификаторов не найден ни в
    манифесте, ни в файлах LGS (gif-поиск пуст). Класс LED-эффекта
    G-клавиш надо перепроверять по живому репорту, а не по этой строке.

E4. § 5 - "M1-M3 ... (hotspots type="shift", id="1|2|3", MSTATE=1..3)":
    в манифесте нет ни <hotspots type="shift">, ни MSTATE. Есть блок
    <macroassignmentmetadata name="MacroAssignment"
    viewid="macroassignment_view"><mstate id="1|2|3"/>. Формулировку надо
    выправить.

E5. § 4 - "на G510 - 1 байт - НЕ копировать": G510 не относится к
    G710+; сравнение вводит в заблуждение - удалить или явно пометить
    как непроверенное.

E6. § 6 - "0x0305" и байты "0x19 0x49 0x51 0xff 0xff 0xff": источник
    указан как "Wattos/... + LS; gsofka-42448", а сама строка не
    восстанавливается ни из одного нового источника. До захвата USBPcap
    нельзя считать даже гипотезой.

E7. § 3 - "149-байтный descriptor" не подтвердился ничем, кроме слова
    "подтверждено LGS-манифестом" в заголовке (§ 3), а манифест о
    дескрипторах молчит. Тесты hid_only.rs (0x046d:c24d) используют
    синтетические ноды (0x0001, 0x0006) и (0x000c, 0x0001) - это
    фикстуры порядка перебора, а не аппаратные значения; usage_id
    второй коллекции (0x0006 или 0x0001) - согласовать с Q2.

E8. § 8 - JSON-пример фикстуры не соответствует схеме FixtureManifest
    (gearport-fixture/src/manifest.rs, deny_unknown_fields):
    - "cases" в спеке - список строк, а схема требует объекты
      {name, channel, relationship} (иначе missing field 'relationship');
    - "identity_ledger" в спеке - объект {kind, kind_value}, а схема
      требует Vec<{principal, representations}>, где principal -
      {kind: "device", id, route: {kind: "raw_hid", vendor_id,
      product_id, usage_page, usage_id}} (RawHid-роут в
      FixtureDeviceRoute есть, manifest.rs:125-134);
    - пример из § 8 не пройдёт FixtureManifest::validate().
    Пример надо переписать по существующим фикстурам в fixtures/devices.

E9. § 3 - "matches_g600(0xff80, 0x0080)" как аргументы: реальная
    сигнатура - 4 параметра (vendor_id, product_id, usage_page, usage_id).
    Мелочь, но при копировании в код даст ошибку.

E10. § 6 - "<Game mode>" строка "0x05 0x19 0x49 0x51" выглядит артефактом
     ввода (латиница/битые байты). Удалить до захвата.

## Не проверено (требует живого устройства / USBPcap)

- Число и длина репортов, NKRO и Consumer-репорт, репорт 3 (4 байта,
  G-кнопки), репорт 6, feature 8 (GET_REPORT всегда отдаёт дефолт),
  feature 9 (маппинг G-клавиш, 2 байта/клавиша), 13 нулевых байт
  (отключение зеркалирования), состояние гейм-мода.

## Вопросы для USBPcap (заполнить на живом 046d:c24d)

Q1. Полный HID report descriptor: сколько интерфейсов, их длины; список
    всех REPORT_ID для input/output/feature; usage/usage_page каждого
    collection (проверить 0xff00).
Q2. Что реально перечисляет Windows (HidHide/драйвер) для 0xc24d: VID,
    PID, usage_page, usage_id всех нод - или 0x0001/0x0006 + 0x000c/0x0001,
    или есть 0xff00.
Q3. Репорт 3: полные 4 байта при нажатии G1, G2, M1 и смене M-состояния -
    подтвердить 0x01..0x06/0x10..0x12 и порядок байт.
Q4. Feature 9: размер (9 или 13), сколько байт на клавишу, где 0x00..0x12.
Q5. Отключение зеркалирования: точный структурный <feature> (ID, размер,
    какие байты ненулевые).
Q6. Feature 8 (LED): подтвердить, что GET_REPORT на 0x07 не отвечает,
    размер данных.
Q7. Гейм-мод: живой REPORT_ID для 0x0305, убрать артефакты E6/E10.
Q8. LED-репорт: подтвердить <leds><<4 (#pragma).

## Допроверки второго прохода (28.12.2026)

- E11 (уточнение источника): "form=display_applet" для Log\G710Device
  в HKCU не найден - только `enabled=REG_SZ "false"`. В спеке (§ 2)
  значения `G710Device` прежде всего описаны как "ключ модуля LGS",
  а не реестровый параметр - конфликта нет, но в отчёте § 2 источника
  формулировку надо уточнить.
- Раскладки: спека § 2 перечисляет INTL, JPN, KOR, DEU, FRA, ITA, CHT;
  в `Resources/G710/Images/Svg/` реально 10 SVG, включая NORDIC, RU,
  SW, и путь - `Images/Svg/`, не `Images/`. Мелкое расхождение, не
  протокольное.
- § 9 интеграции: образец `g600.rs` существует (4-параметрная
  `matches_g600`), ветка G600 в `standalone.rs` на месте
  (использует `matches_g600`), `gearport-legacy` в воркспейсе ещё
  нет - как и заявлено в спеке ("новый крейт").
- E10: строка спеки § 102 в текущем файле читается `0x05 [game mode]
  0x19 0x49 0x51 0xff 0xff 0xff` - артефакт "латиница" в нём уже
  отсутствует, редактура прошла; остаётся только вопрос Q7 (гейм-
  режим) до захвата.

## Вердикт

- Идентичность (0x046d:c24d, usage_page 0xff00, модель
  Logitech.Gaming.Keyboard.G710) подтверждена манифестом.
- Все поведенческие команды (репорты 3/6/8/9, 13 байт, гейм-мод) -
  не проверены на живом устройстве: спека правильно помечает их как
  гипотезы, но E1-E5 - фактические ошибки, которые надо исправить в
  спеке до захвата; E6-E10 - ошибки в ссылках/примерах спеки.
- Код не менялся (по условию задачи).