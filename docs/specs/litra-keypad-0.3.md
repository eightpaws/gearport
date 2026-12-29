# 0.3: каркас detect/категория для Litra и Keypad/Stream-Deck-класса

Статус: **спецификация-каркас (skeleton)**, дата 29.12.2026. Ветка
`wave37/w6`, worktree `D:\work\gearport-wt\w6`. Код каркаса:
`crates/openlogi-device-registry/src/category.rs`; имена моделей:
`crates/openlogi-device-registry/src/litra.rs` (`LitraModel::name`);
потребители: `crates/openlogi-device/src/inventory/hid_only.rs`
(`HidOnlyProduct.kind`), `crates/openlogi-device/src/inventory/mappings.rs`
(`IlluminationLight`), `crates/openlogi-cli/src/cmd/devices.rs`
(`hid_only_row`). Фикстура: `fixtures/raw-hid/litra-keypad-0.3/records.json`;
тесты: `crates/gearport-qa/tests/litra_keypad_skeleton.rs` + `#[cfg(test)]`
в `category.rs`, `hid_only.rs`, `mappings.rs`.

Правило волны: **данных протокола нет - не выдумываем идентичности и
байты**. Каркас отвечает «категория + название» и ничего больше;
неподтверждённая идентичность не получает ни имени, ни пути записи.

## 1. Что уже подтверждено в репозитории

| Устройство | Идентичность | Протокол | источник |
|---|---|---|---|
| Litra Glow (046d:c900) | usage `ff43:0202` (записываемая vendor-коллекция) | подтверждён: HID++ `0x1990` + raw-фолбэк | `openlogi-device-registry/src/litra.rs`, `docs/DECISIONS.md` 2026-10 |
| Litra Beam (046d:c901) | тот же usage | подтверждён: там же | `openlogi-device-registry/src/litra.rs` |
| MX Creative Keypad (046d:c354) | только USB (wired, HID++ 4.5) | `0x0005` DeviceType = `None`; LCD-канал `0x13/0x14` подтверждён железом 2026-10 | `openlogi-device-registry/src/keypad.rs`, `openlogi-device/src/keypad_vendor.rs` |

Единственный источник ID в репозитории - таблицы `openlogi-device-registry`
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
  `openlogi-hid` (`0x1990`, подтверждён), LCD-канал клавиатуры - в
  `openlogi-device` (подтверждён железом). Каркас отвечает за
  «опознать и назвать», не за «управлять».
- не создаёт идентичности для продуктов, которых нет в репозитории:
  у Logitech нет Stream-Deck-класса в реестре; `ProgrammableController`
  (0x0005, 17) - слово словаря, не подтверждённое ни одним продуктом,
  остаётся `Unknown` (тест в `mappings.rs`).
- не дублирует вердикт `kind`: клавиатура - `Numpad` на прямом пути
  (`mappings::direct_identity_kind`), свет - `Light` на standalone-пути
  (`inventory::standalone`).

## 3. Потребители каркаса

- `HidOnlyProduct.kind` (`openlogi-device`): продукт, который хост
  перечисляет без HID++-узла, получает `kind` из таблиц, если таблица
  его называет, иначе `None` (строка остаётся `Unknown`). Свет без
  vendor-коллекции (#2188-форма) теперь заявлен как `Light`.
- `devices --json` (`openlogi-cli`): `kind` строки `hid-only` берётся из
  `HidOnlyProduct.kind`; форма строк и оставшиеся поля не менялись.
- `map_device_type` (`mappings.rs`): `IlluminationLight` (16) больше не
  проваливается в `Unknown` - словарь HID++ сам называет свет светом.

IPC не затронут: `HidOnlyProduct` не едет по IPC-каналу, а
`DeviceKind::Light` - существующий вариант, новых полей инвентаря
нет.

## 4. Фикстура `fixtures/raw-hid/litra-keypad-0.3/records.json`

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