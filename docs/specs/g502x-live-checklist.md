# G502 X через C547: чек-лист живой ручной проверки

Статус: WP4, 28.12.2026. Ветка `wave6/w6`,
worktree `D:\work\gearport-wt\w6`. Фаза `72h-C-w7b` (28.12.2026,
`wave10/w7`): строки вывода `0x8110`/`select_named_device`/
`spy stopped, onboard mode restored`/`no online HID++ device found`/
`reading hardware directly`/`DPI round-trip OK` сверены с кодом
(`cmd/diag/*.rs`, `cmd/list.rs`, `cmd/devices.rs`) — противоречий нет;
`stock_dpi_presets` G502_X = `[800, 1200, 1600, 2400, 3200]`,
`model_keys ["0409f", "1409f"]`, 11 слотов — подтверждено
`gearport-core/src/binding/gaming.rs`.

Цель: пошаговая ручная проверка G502 X LIGHTSPEED
(`046d:409f`) через приёмник Logitech Lightspeed
(`046d:c547`) — кнопки, 11 слотов `0x8110`, G-Shift,
DPI и батарея — с ожидаемым результатом каждого шага
и порядком отката. Код не меняется.

Связанные документы:

- `fixtures/devices/g502-x-lightspeed-001/` — кассета
  этой же пары: приёмник C547 (слот 1, `4F4C5201`,
  wpid `0x409f`), батарея 69 % / good / discharging;
- `fixtures/README.md` § «g502-x-lightspeed-001» — что
  кассета фиксирует и чего в ней нет;
- `docs/CONFIGURATION.md` § «Shape» — `bindings`,
  `gshift_bindings`, `onboard_memory`, `dpi`,
  авто-включение хост-режима;
- `docs/specs/devinfo-contract.md` — поля `battery`,
  формат маршрута `slot N on receiver <uid>`;
- `docs/USAGE.md` § «diag mouse-buttons» — слот-спай.

## 0. Факты окружения (проверено 28.12.2026 на этом ПК)

| Факт | Значение |
|---|---|
| Приёмник | `USB\VID_046D&PID_C547`, `LIGHTSPEED Receiver`, `Status OK`, `gearport list` видит `Lightspeed Receiver (<REDACTED_SERIAL>, vid=046d pid=c547)` |
| Мышь | `G502 X LS`, `wpid 0x409f`, слот 1; в момент проверки **в спячке**: `slot 1 ○ G502 X LS (mouse, wpid=409f, battery=—)`, `gearport diag *` отвечают `no online HID++ device found` |
| G HUB | установлен и запущен (`lghub_agent`, `lghub_system_tray`, `lghub_updater`); мешает: удерживает хост-режим и `0x8110` |
| Сборка | `D:\work\gearport\cargo-msvc.cmd build -p gearport` — `Finished dev profile ... in 33.70s`, бинарь `target\debug\gearport.exe` |
| Агент | не запущен: `gearport list` печатает `(no agent reachable — reading hardware directly)` |

Главное правило всего чек-листа:

1. **Разбудить мышь** (любой клик) — спящая мышь не
   отвечает на `0x8110`/`0x8100`/`0x1004`, и диагностика
   падает на `no online HID++ device found`.
2. **Закрыть G HUB** (иконка в трее → выход) — иначе
   `diag mouse-buttons` получит `HostMode`: «the mouse is
   in host mode, so G HUB or another program owns its
   button spy».
3. **Агент (GUI) — запущен**, если проверяем слой G-Shift
   и настройки через конфиг: агент сам держит хост-режим
   и маршрутизирует мышь.

## 1. Инвентаризация

```text
gearport list
gearport devices
gearport devices --json
```

Ожидаемо (`gearport list`, агент выключен):

```text
(no agent reachable — reading hardware directly)
Lightspeed Receiver (<REDACTED_SERIAL>, vid=046d pid=c547)
  └─ slot 1 ● G502 X LS (mouse, wpid=409f, battery=69% good (discharging))
```

Признак бодрствования — `●`. `○` и `battery=—` — мышь
спит: разбудить и повторить.

Ожидаемо (`gearport devices`):

```text
receiver   Lightspeed Receiver (046d/c547) transport=lightspeed
paired     G502 X LS (046d/409f) transport=unknown
camera     Logi C310 HD WebCam (046d/081b) transport=uvc
3 devices
```

`gearport devices --json`: `count: 3`, `schema_version:
1`, у мыши `kind: "mouse"`, `pid: "409f"`, поле
`battery` заполнено (`percentage`, `level`, `status`);
`private_suppressed: true`, `source: "direct"` — пока
агент не запущен.

## 2. Кнопки и 11 слотов `0x8110`

```text
gearport diag mouse-buttons --device G502 --duration 120
```

`--device G502` не обязателен (один онлайн-девайс
выберется сам), но при нескольких приёмниках/мышах
селектор обязателен: `select_named_device` возьмёт
точное вхождение или выдаст ошибку перечисления.

Ожидаемый заголовок:

```text
device: G502 X LS (slot 1 on receiver <REDACTED_SERIAL>)
  slots: 11
  host-mode mapping: …
  host mode is on until the watch ends: a slot mapped to 0 sends nothing; if you interrupt the command, switch the mouse off and on
  press and release each button, one at a time (120 s)
```

Дальше — по одной кнопке, с паузами. Формат строки на
каждое нажатие: `<0x-маска>  slot <n> (G<n+1>)` (например
`0x0020  slot 5 (G6)`), на отпускание — `0x0000  released`.
Слотов 11, нумерация слота 0-базовая: `slot 0` — `G1`
(комментарий `HeldSlots`: `` "slot `n` is `G{n + 1}`" ``).

Ожидаемый порядок нажатий (напрямую из
`G502_X_LIGHTSPEED.slots` в
`crates/gearport-core/src/binding/gaming.rs`):

| # | Кнопка | Ожидаемая строка |
|---|---|---|
| 1 | ЛКМ | `slot 0 (G1)` |
| 2 | ПКМ | `slot 1 (G2)` |
| 3 | СКМ | `slot 2 (G3)` |
| 4 | «Назад» | `slot 3 (G4)` |
| 5 | Снайпер (DPI-Shift) | `slot 4 (G5)` |
| 6 | «Вперёд» | `slot 5 (G6)` |
| 7 | Колесо влево | `slot 6 (G7)` |
| 8 | Колесо вправо | `slot 7 (G8)` |
| 9 | G9 (за колесом) | `slot 8 (G9)` |
| 10 | G8 (впереди G9) | `slot 9 (G10)` |
| 11 | G7 (сзади) | `slot 10 (G11)` |

Примечания:

- слот 9 (`G9`) циклит онбординг-профили, хост-эквивалента
  нет — в ожидаемом поведении это «ничего не происходит»,
  это норма (комментарий в `gaming.rs`);
- активный онбординг-профиль может не репортить
  неназначенный слот — `mouse-buttons` сам ставит мышь
  в хост-режим на время наблюдения, и **останавливать
  операцию целиком** (таймаут, кнопка, `Ctrl+C`) — тогда
  в конце: `spy stopped, onboard mode restored`. Прерывание
  посреди наблюдения оставляет хост-режим до
  выключения/включения мыши (отсюда предупреждение).
- если команда упала с ошибкой `the mouse is in host mode, so G
  HUB or another program owns its button spy; quit it,
  then run this again...` — закрыть G HUB, при
  повторении — выключить/включить мышь.

## 3. Фича-тейбл

```text
gearport diag features
```

Ожидаемо: секция `device: G502 X LS (slot 1 on receiver
<REDACTED_SERIAL>)`, таблица `idx | id | ver | flags` и
`(N feature entries)`. Сверка: список совпадает с
`fixtures/devices/g502-x-lightspeed-001/cases/feature-table.json`
(живой G502 X: `0x1004` батарея, `0x8100` онбординг,
`0x8110` спай кнопок, `0x2121`, `0x2202` и др.).

## 4. DPI

```text
gearport diag dpi
```

Команда сама делает полный цикл: чтение → запись
соседнего значения → чтение обратно → **возврат
исходного** → отчёт. Ожидаемо:

```text
device: G502 X LS (slot 1 on receiver <REDACTED_SERIAL>)
  current DPI: 1600
  supported DPI: …
  writing DPI: <соседний из списка>
  read-back DPI: <то же>
  restoring DPI: 1600
✓ DPI round-trip OK
```

`1600` — фактический текущий уровень по кассете
(`profile.json: dpi.value.current = 1600`; третий
уровень из `stock_dpi_presets = [800, 1200, 1600, 2400,
3200]` в `gaming.rs`).

Ручной вариант (через агент, если он запущен):

```text
gearport api dpi --device <ID>            # чтение
gearport api dpi --device <ID> --set 800  # мгновенная запись
gearport api dpi --device <ID> --set 1600 --save   # с сохранением в конфиг
```

Ожидаемо: `ok: true`, `current` меняется; `--save`
пишет `[devices."receiver:<uid>:slot:1"].dpi = 800`.

Откат: `gearport api dpi --device <ID> --set 1600
--save`, либо `gearport diag dpi` (восстанавливает сам),
либо `[devices."…"].dpi = 1600` в конфиге +
`gearport api reload`.

## 5. G-Shift (слой)

G-Shift — действие `Action::GShift` («G-Shift
(Hold)», в каталоге `not_pickable` — только для
удержания). Проверка через GUI:

1. Запустить `cargo run -p gearport-desktop` (или
   установленное приложение), выбрать `G502 X LS` →
   вкладка **Buttons**. Для C547-маршрута устройство
   персистентно, слой виден.
2. На **Normal**-слое назначить одной из кнопок
   `G-Shift` — например, `G7`. В пикере действий
   `G-Shift (Hold)` доступен только на Normal-слое
   и только при известном G502 X-лейауте.
3. Переключить слойбар **Normal | G-Shift**, назначить
   `G8` действие `Copy` (или любое опознаваемое).
4. Проверка: зажать `G7` (теперь G-Shift) и нажать
   `G8` — срабатывает `Copy`. Отпустить. В обычном
   режиме `G8` по-прежнему делает то, что назначено
   на Normal-слое.

Тот же сценарий через `config.toml`
(`%USERPROFILE%\.config\gearport\config.toml`,
ключ — `receiver:<uid>:slot:1`, uid приёмника из
`gearport list`):

```toml
[devices."receiver:<REDACTED_SERIAL>:slot:1"]
bindings = { G7 = "GShift" }
gshift_bindings = { G8 = "Copy" }
```

`gearport api reload` — агент перечитывает. Ожидания
(по `docs/CONFIGURATION.md` § «Shape»):

- слой `gshift_bindings` переопределяет действия
  кнопок **только пока зажата** кнопка с `GShift`;
  кнопка, которой в слое нет, держит обычное название
  назначения;
- G-Shift или переназначенная кнопка, которую мышь
  репортит только в хост-режиме, **включают хост-режим
  автоматически** (при пустом `onboard_memory`);
  `onboard_memory = "off"` — принудительный хост-режим.

Откат:

1. Удалить `gshift_bindings` и запись `bindings`
   для `G7` из `config.toml` (или в GUI: снять
   назначения, оставить слой Normal).
2. `gearport api reload`.
3. `config.toml.backup.1..5` — автоматические бэкапы
   рядом с файлом (GUI пишет атомарно); при правке
   руками — вернуть `"G7"` без `gshift_bindings`.

## 6. Батарея

```text
gearport diag battery
```

Ожидаемо: одна строка — сырые поля батареи. G502 X
репортит через `0x1004`: `device: G502 X LS (slot 1 on
receiver <REDACTED_SERIAL>)` + строка с `level`/`status`.
Сверка: `gearport list` → `battery=69% good
(discharging)` — те же цифры.

Ожидаемый отказ (мышь спит/выключена):

```text
Error: no online HID++ device found — is a Logi device paired and awake?
```

Действие: разбудить мышь, повторить.

Зарядка через C547 не проверяется: G502 X не заряжается
через приёмник. Для статуса `charging` нужен кабель в
самой мыши — вне рамок этого чек-листа (по кассете
`status = discharging`).

## 7. Итоговый откат

1. `bindings`/`gshift_bindings` — убрать тестовые
   записи из `config.toml` (или откатить
   `config.toml.backup.*`).
2. `gearport api reload` (агент) без перезагрузки
   конфига хвост не оставляет.
3. Хост-режим: если прервали `diag mouse-buttons` —
   выключить мышь и включить (питание); иначе слот-спай
   держит хост-режим дольше окна наблюдения.
4. Батарея/DPI — проверены выше: `diag dpi` вернул
   `before`, батарея — пассивное чтение.
5. Финальная сверка:

```text
gearport list
gearport diag features
```

Ожидаемо: `slot 1 ● G502 X LS … battery=…`; фича-тейбл
на месте.

## 8. Критерии приёмки

- [ ] `gearport list` показывает `slot 1 ● G502 X LS`
      с `battery=<NN>% <level> (<status>)`;
- [ ] `gearport diag mouse-buttons` печатает `slots: 11`
      и все 11 строк `slot <n> (G<n+1>)` по нажатию;
- [ ] `spy stopped, onboard mode restored` после
      полной остановки слот-спая;
- [ ] `gearport diag features` — фича-тейбл совпадает
      с кассетой `g502-x-lightspeed-001`;
- [ ] `gearport diag dpi` — `✓ DPI round-trip OK`,
      `current DPI` восстановлен;
- [ ] G-Shift: слой `G8 = "Copy"` срабатывает только
      при зажатом `G7 = "GShift"`; откат возвращает
      обычные назначения;
- [ ] `gearport diag battery` читается, `list`
      совпадает;
- [ ] сборка: `D:\work\gearport\cargo-msvc.cmd build -p
      gearport` — `Finished`, без ошибок.

## 9. Источники

- `crates/gearport-core/src/binding/gaming.rs` —
  `G502_X_LIGHTSPEED`: 11 слотов (`model_keys
  ["0409f", "1409f"]`), снайпер на слоте 4, «вперёд» на
  слоте 5, `stock_dpi_presets = [800, 1200, 1600, 2400,
  3200]` (прочитаны из ROM-профиля 1 через `0x8100`,
  дефолтный индекс — третий уровень);
- `crates/gearport-cli/src/cmd/diag/mouse_buttons.rs` —
  форматы `device:`, `slots:`, `host-mode mapping:`,
  `slot <n> (G<n+1>)`, `spy stopped, onboard mode
  restored`, условие `HostMode`-ошибки;
- `crates/gearport-cli/src/cmd/diag/{dpi,battery,features,onboard}.rs`,
  `crates/gearport-cli/src/cmd/api.rs` — выходы
  `✓ DPI round-trip OK`, `current DPI`, батареи,
  `--set`/`--save`;
- `crates/gearport-core/src/binding/action.rs` —
  `Action::GShift` («G-Shift (Hold)», `not_pickable`);
- `crates/gearport-core/src/config/device.rs` —
  `gshift_bindings: BTreeMap<ButtonId, Action>`;
- `crates/gearport-core/src/config/tests/device_settings.rs`
  — `gshift_layer_roundtrips_and_needs_host_mode`,
  `gshift_is_held_only_by_a_plain_binding` (только
  `Binding::Single` держит G-Shift, не `LongPress`);
- `crates/gearport-desktop/src/app/detail.rs` —
  `gshift_layer_bar` (`Normal | G-Shift`) показывается
  только для персистентного устройства с гейминг-лейаутом;
- `fixtures/devices/g502-x-lightspeed-001/profile.json` —
  батарея 69 % / good / discharging, `dpi.current =
  1600`, `onboard_profiles: true`;
- `docs/CONFIGURATION.md` § «Shape» — `gshift_bindings`,
  `onboard_memory`, авто-хост-режим.
