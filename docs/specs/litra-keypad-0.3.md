# 0.1.0: каркас detect/категория для Litra и Keypad/Stream-Deck-класса

Статус: **спецификация-каркас (skeleton)**, дата 29.12.2026; волна 0.1.0-2
(ветка `wave39/w3`, worktree `D:\work\gearport-wt\w3`) добавила вердикт
чтения/управления - см. §6. Ветка
`wave37/w6`, worktree `D:\work\gearport-wt\w6`. Код каркаса:
`crates/gearport-device-registry/src/category.rs`; имена моделей:
`crates/gearport-device-registry/src/litra.rs` (`LitraModel::name`);
потребители: `crates/gearport-device/src/inventory/hid_only.rs`
(`HidOnlyProduct.kind`), `crates/gearport-device/src/inventory/mappings.rs`
(`IlluminationLight`), `crates/gearport-cli/src/cmd/devices.rs`
(`hid_only_row`). Фикстура: `fixtures/raw-hid/litra-keypad-0.1.0/records.json`;
тесты: `crates/gearport-qa/tests/litra_keypad_skeleton.rs` + `#[cfg(test)]`
в `category.rs`, `hid_only.rs`, `mappings.rs`.

Правило волны: **данных протокола нет - не выдумываем идентичности и
байты**. Каркас отвечает «категория + название» и ничего больше;
неподтверждённая идентичность не получает ни имени, ни пути записи.

## 1. Что уже подтверждено в репозитории

| Устройство | Идентичность | Протокол | источник |
|---|---|---|---|
| Litra Glow (046d:c900) | usage `ff43:0202` (записываемая vendor-коллекция) | подтверждён: HID++ `0x1990` + raw-фолбэк | `gearport-device-registry/src/litra.rs`, `docs/DECISIONS.md` 2026-10 |
| Litra Beam (046d:c901) | тот же usage | подтверждён: там же | `gearport-device-registry/src/litra.rs` |
| MX Creative Keypad (046d:c354) | только USB (wired, HID++ 4.5) | `0x0005` DeviceType = `None`; LCD-канал `0x13/0x14` подтверждён железом 2026-10 | `gearport-device-registry/src/keypad.rs`, `gearport-device/src/keypad_vendor.rs` |

Единственный источник ID в репозитории - таблицы `gearport-device-registry`
(`LITRA_DEVICES`, `KEYPADS`). Каркас `category::detect` - lookup в них,
не параллельная таблица.

## 2. Каркас `category.rs` (что делает и чего не делает)

- `Category` - категория инвентаря: `Light` (`"light"`) и `Keypad`
  (`"keypad"`), `as_str()` - стабильные нижние регистры для вывода.
- `Detected { category, name }` - категория и маркетинговое имя из
  таблицы (`LitraModel::name()` для Litra, `KeypadDescriptor::name` для
  клавиатуры).
- `detect(vendor_id, product_id) -> Option<Detected>` - голый VID/PID:
  Litra через `LITRA_DEVICES` (по паре vendor+product), клавиатура через
  `find_keypad`. Неочевидная идентичность всегда `None` - каркас не
  угадывает.

Чего каркас **не** делает намеренно:

- не добавляет ни одного нового пути записи. Запись Litra живёт в
  `gearport-hid` (`0x1990`, подтверждён), LCD-канал клавиатуры - в
  `gearport-device` (подтверждён железом). Каркас отвечает за
  «опознать и назвать», не за «управлять».
- не создаёт идентичности для продуктов, которых нет в репозитории:
  у Logitech нет Stream-Deck-класса в реестре; `ProgrammableController`
  (0x0005, 17) - слово словаря, не подтверждённое ни одним продуктом,
  остаётся `Unknown` (тест в `mappings.rs`).
- не дублирует вердикт `kind`: клавиатура - `Numpad` на прямом пути
  (`mappings::direct_identity_kind`), свет - `Light` на standalone-пути
  (`inventory::standalone`).

## 3. Потребители каркаса

- `HidOnlyProduct.kind` (`gearport-device`): продукт, который хост
  перечисляет без HID++-узла, получает `kind` из таблиц, если таблица
  его называет, иначе `None` (строка остаётся `Unknown`). Свет без
  vendor-коллекции (#2188-форма) теперь заявлен как `Light`.
- `devices --json` (`gearport-cli`): `kind` строки `hid-only` берётся из
  `HidOnlyProduct.kind`; форма строк и оставшиеся поля не менялись.
- `map_device_type` (`mappings.rs`): `IlluminationLight` (16) больше не
  проваливается в `Unknown` - словарь HID++ сам называет свет светом.

IPC не затронут: `HidOnlyProduct` не едет по IPC-каналу, а
`DeviceKind::Light` - существующий вариант, новых полей инвентаря
нет.

## 4. Фикстура `fixtures/raw-hid/litra-keypad-0.1.0/records.json`

Один specimen, три подтверждённые записи (`confirmed-registry`:
`litra-glow`, `litra-beam`, `mx-creative-keypad` - категория, имя,
идентичность из таблиц) и одна `no-data`-заглушка
`programmable-controller-console` (`[hypothesis]`: идентичность null,
категория null, имени семейства нет). Записи фикстуры и `detect`
сверяются тестами `gearport-qa`.

## 5. Что следующий шаг (не эта волна)

1. Litra: подтверждённые остальные PID (если появятся в реестре
   вендора) - одна строка в `LITRA_DEVICES`, каркас подхватит сам.
2. Keypad/консоли: зонд + верификация `ProgrammableController` на живом
   железе; пока - `Unknown`.
3. `HidOnlyProduct` не расширяется дальше: категория и имя живут в
   таблицах, строка - только отображение.

## 6. Волна 0.1.0-2: вердикт `Control` (чтение/управление)

Волна 0.1.0-2 (`wave39/w3`) расширила `category::Detected` вердиктом
чтения/управления - единственным решением «можно ли этому семейству
читать/писать, и чем подтверждено». Владелец вердикта - реестр
(`gearport-device-registry::category`), владельцы путей записи - как
и раньше: `gearport-device::write::litra` (`0x1990 Illumination` +
raw-фолбэк, подтверждены HID++ и DECISIONS 2026-10) и
`gearport-device::key_display`/`keypad_vendor` (канал `0x13/0x14`,
подтверждён железом, но это **не** HID++).

- `Control::Illumination` - подтверждённая HID++ 0x1990: чтение
  (`getIllumination`, `getBrightness`) и запись (`setIllumination`,
  `setBrightness`, `setColorTemperature`) в `gearport-hidpp`'s
  `IlluminationFeature`; Litra - единственная семья с этим вердиктом.
- `Control::DryRun` - идентичность подтверждена, но подтверждённых
  HID++ чтения/записи нет: всё сверх распознавания - dry-run/план.
  Keypad: маршрутизация клавиатуры (`DeviceKind::Numpad`) принадлежит
  `mappings::direct_identity_kind`, грид-клавиши и LCD - vendor-канал
  (`0x13`/`0x14`), не фича HID++; вердикт по HID++ - `DryRun`.
- `Detected::control() -> Control` - вердикт из таблицы; `Control::as_str`
  - стабильные метки `"illumination"`/`"dry-run"` для вывода.
- Неизвестная идентичность не получает вердикта: вердикт живёт только
  за записями, которые таблицы уже называют.

Фикстура `records.json` расширена полем `control` (значения вердикта;
для `[hypothesis]`-заглушки - `null`); сверяет тест
`gearport-qa/tests/litra_keypad_skeleton.rs::the_fixture_control_agrees_with_the_detected_verdict`.

Ни одного нового пути записи волна не добавила: вердикт - решение
«возможно ли», а не механика. Как только `ProgrammableController`
получит зонд и железо ( п.5), семье появится свой вердикт - и
потребители встанут за ним, а не за параллельной таблицей.