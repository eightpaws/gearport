# LGS / G HUB -> Gearport: маппинг профилей и назначений (WP7)

Дата: 28.12.2026. Ветка: `wave8/w8`, worktree `D:\work\gearport-wt\w8`.
Код не меняется: документ - семантический слой над
`docs/specs/migrate-contract.md` (контракт `gearport migrate`) и
`docs/specs/lgs-settings.md` / `lgs-settings-sample.md` /
`ghub-settings-schema.md` (источники). Он отвечает на вопрос «какая
конструкция LGS/G HUB в какую сущность Gearport превращается, а какая не
превращается вовсе».

Реализация на сегодня:

- `gearport-migrate`: детекция обоих источников + план для G HUB
  (`crates/gearport-migrate/src/plan.rs`, утилита `tools/migrate_plan.py`);
- `openlogi migrate detect` в CLI (только детекция);
- `gearport-legacy`: декодер G710+ raw-HID (только чтение, без записи).

## 1. Целевая модель Gearport (куда маппим)

Всё живёт в `config.toml` (см. `docs/CONFIGURATION.md`); сущности -
`[devices."<physical-key>"]` + `[apps.<alias>]`
(`crates/openlogi-core/src/config/device.rs`, `.../app.rs`):

| Сущность | Поле | Тип |
|---|---|---|
| Привязки кнопок | `bindings` | `BTreeMap<ButtonId, Binding>` |
| Слой G-Shift (мышь G-серии) | `gshift_bindings` | по кнопкам, `G7 = "Copy"` |
| G-клавиши GPC-клавиатур (HID++ `0x8010`) | `g_key_owner`, `bindings` как `KeyG1..KeyG5`, `M2:KeyG1`, `KeyMR` | `GKey G1..G5`, три профиля M1-M3 |
| Пер-апп оверлеи | `per_app_bindings` | `BTreeMap<app-id, BTreeMap<ButtonId, Action>>` |
| Алиасы приложений | `[apps.<alias>]` | Windows: путь в нижнем регистре или `exe:<имя>.exe` |
| Ступени DPI | `dpi_presets` | `Vec<Dpi>` (скаляр `u16`) |
| Текущий DPI | `dpi` | `Option<Dpi>` |
| SmartShift | `smartshift` | `mode` + `auto_disengage` + `torque` |
| Частота опроса | `report_rate` | `Option<ReportRate>` |
| Скорость курсора | `pointer_speed` | `Option<PointerSpeed>` |
| Подсветка | `lighting` | `enabled` + `color` (`RRGGBB`) + `brightness` |
| Блокировка клавиш | `disabled_keys` | `BTreeSet<DisableKey>` |
| Профиль в памяти мыши (HID++ `0x8100`) | `onboard_memory` | `"off"` / `{ profile = n }` |
| Режим колеса | `smooth_wheel`, `invert_scroll`, `scroll_resolution` | булевы/`ScrollResolution` |

Каталог действий (`Action`,
`crates/openlogi-core/src/binding/action.rs`) - единственный словарь
действий кнопок: `None`, `LeftClick`, `RightClick`, `MiddleClick`,
`MouseBack`, `MouseForward`, `Copy`, `Paste`, `Cut`, `Undo`, `Redo`,
`SelectAll`, `Find`, `Save`, `BrowserBack`, `BrowserForward`, `NewTab`,
`CloseTab`, `ReopenTab`, `NextTab`, `PrevTab`, `ReloadPage`,
`MissionControl`, `AppExpose`, `PreviousDesktop`, `NextDesktop`,
`ShowDesktop`, `LaunchpadShow`, `LockScreen`, `Screenshot`, `CaptureRegion`,
`PlayPause`, `NextTrack`, `PrevTrack`, `VolumeUp`, `VolumeDown`,
`MuteVolume`, `CycleDpiPresets`, `SetDpiPreset(n)`, `ToggleSmartShift`,
`ScrollUp/Down`, `HorizontalScrollLeft/Right`, `CustomShortcut(chord)`,
`Sleep`, `TypeText`, `RunAppleScript`, `RunShellCommand`, `Workflow`,
`ShowActionsRing`, `OpenApplication`, `HoldShortcut`,
`TapKeyHoldingModifiers`, `TogglePrecisionMode`, `NextDpiPreset`,
`PreviousDpiPreset`, `DpiShift`, `GShift`, `Previous/NextKeypadPage`,
`HoldModifier`, `EasySwitchChannel1..3`.

Кнопки (`ButtonId`, `.../binding/button.rs`): `LeftClick`, `RightClick`,
`MiddleClick`, `Back`, `Forward`, `DpiToggle`, `Thumbwheel`,
`ThumbwheelScrollUp/Down`, `GestureButton`, `HapticPanel`,
`WheelTiltLeft/Right`, `G6..G9`, `Grid(..)`, `Control(Cid)`,
игровые клавиши (`KeyG1..KeyG5`, `KeyM1..KeyM3`, `KeyMR`, с префиксами
профиля `M2:`/`M3:`).

## 2. LGS 9.04 -> Gearport

### 2.1 Структура -> цель

| Конструкция LGS | Цель в Gearport | Статус |
|---|---|---|
| Файл `profiles\{GUID}.xml` целиком | `DeviceConfig` устройства (`[devices."<key>"]`) | 1:1 по имени/структуре |
| `<profile name>` | Имя/алиас устройства (`custom_name`) | 1:1 |
| `<assignments devicecategory>` | Выбор категории: `Logitech.Gaming.Keyboard` / `.Mouse` / `.Mouse.G300` / `.Function.Keyboard` / `.LeftHandedController` / `.Speakers` | выбор панели, не привязка |
| `contextid` (`G1..G29`, `Button1..Button9`) | `ButtonId` (см. 2.2) | по таблице 2.2 |
| `shiftstate` 1 (обычный) | `bindings` | 1:1 |
| `shiftstate` 2/3 (мышь G-серии) | `gshift_bindings` | 1:1 для мышей G-серии |
| `shiftstate` 2/3 (клавиатура) | нет цели | не мигрируется (см. 2.5) |
| `shiftstate` 4 (`Function.Keyboard`) | нет цели | G-сдвиг-слой клавиатуры LGS; у Gearport аналогов нет |
| `macroguid` -> `<macro>` | `Action` (типы 2.3) | по таблице 2.3 |
| `repeatmode` (`pressed`/`toggle`), `repeatdelay` | нет прямой цели; задержки есть только в `Workflow` | ограниченно |
| `<reportrate rate>` | `report_rate` устройства | 1:1 (пишется на устройство при реконнекте) |
| `<dpitable>` x5 уровней | `dpi_presets` + `dpi` | 1:1 с ограничениями (2.4) |
| `<movement speed>` | `pointer_speed` | 1:1 |
| `<movement acceleration>` | нет цели | ускорение курсора не моделируется |
| `<powermode>` | нет цели | не моделируется |
| `<backlight color="#RRGGBB">` | `lighting.color` | только для поддерживаемого устройства |
| `<script>` (Lua) | нет цели | не мигрируется (2.5) |
| `<signature>` | нет цели | подпись исполняемого файла LGS, не переносится |
| `settings.json` -> `current_profile_id` | выбор активного профиля | 1:1 |
| `settings.json` -> `gameApplets["<путь>.exe"]` + `profile_guid` | `[apps.<alias>]` (Windows: путь в нижнем регистре или `exe:<имя>.exe`) + `per_app_bindings` / `action_ring.per_app` | переформулируется: у Gearport пер-апп - оверлей привязок, не смена профиля целиком |
| `settings.json` -> `mainapp.autostart` | автозапуск агента (settings) | 1:1 по смыслу |
| `settings.json` -> `mainwindow.lastUsedDevice` | не мигрируется | состояние UI |
| `ghubDevices.json` | только маркер конфликта в `detect` | не мигрируется |

### 2.2 `contextid` -> `ButtonId`

- `Button1..Button9` (категория `Mouse`/`Mouse.G300`):
  - `Button1..3` -> `LeftClick`, `RightClick`, `MiddleClick`;
  - `Button4`, `Button5` -> `Back`, `Forward` (через OS-hook);
  - `Button6..` - боковые кнопки: в ОС видны как стандартные кнопки мыши,
    на host-уровне это `Control(Cid)` при диверсии, иначе - нативно;
    1:1 `ButtonId` нет.
- `G6..G9` (категория `Mouse`, дивертируемые контролы `0x1b04`):
  `ButtonId::G6..G9`, это единственные G-кнопки мыши в каталоге (см.
  `G_BUTTONS = G6..G9` в `plan.rs`).
- `G1..G5`, `G10..G29` (мышь): нет 1:1 `ButtonId` - та же причина, что и в
  G HUB-плане: кнопки существуют на хост-поверхности, а не как
  дивертируемые контролы (5.1).
- `G1..G12` (категория `Keyboard`, G710): нет 1:1 - G-ключи G710 живут в
  памяти на борту и не дивертируются (раздел 5.2).
- `G1..G5`, `KeyM1..KeyM3`, `KeyMR` (категория `Keyboard`, GPC
  `0x8010`, например G913/G915): `KeyG1..KeyG5` на M1, `M2:KeyG1..` на
  M2/M3, `KeyM1..KeyM3`, `KeyMR` - 1:1 при `g_key_owner = "openlogi"`.

### 2.3 Типы макросов LGS -> `Action`

| LGS-конструкция | Gearport `Action` |
|---|---|
| `<keystroke><key value="F11"/><modifier value="LALT"/>...` | `CustomShortcut(KeyCombo)`; токены `+`-формы (`KeyCombo::from_str`); импортируются имя и `guid` для сопоставления |
| `<natural/>` (обычные клавиши, `hidden="true"`) | тот же `CustomShortcut` без модификаторов |
| `<mousefunction><do task="leftclick"/>` | `LeftClick` |
| `task="rightclick"` / `middleclick` | `RightClick` / `MiddleClick` |
| `task="back"` / `forward` | `MouseBack` / `MouseForward` |
| `<hotkeys><do task="cut|copy|paste"/>` | `Cut` / `Copy` / `Paste` |
| `<function><do task="dpiup"/>` / `dpidown` / `defaultdpi` | управление списком `dpi_presets` и текущим `dpi`, не одна привязка |
| `task="dpicycling"` | `CycleDpiPresets` |
| `task="dpishift"` | `DpiShift` |
| `task="modeswitch"` | нет цели |
| `<multikey><mousebutton button="left" direction="down"/>` | `LeftClick` (тап); направления `up` - снятие |
| `<macro repeatmode="pressed|toggle" repeatdelay="N">` | повтор не поддерживается; задержки - только внутри `Workflow` |

Комбинация клавиш целиком (несколько `<keystroke>` в одном макросе)
маппится в `Workflow(<WorkflowStep>)` или несколько `CustomShortcut` -
решение за мигратором по содержимому.

### 2.4 DPI и колесо

- `<dpitable syncxy defaultindex shiftindex>` -> `dpi_presets`:
  уровни `x=y` (`syncxy=1`) пишутся как есть; каждый `enabled=1` входит в
  список, `defaultindex` -> `dpi`; `syncxy=0` (разные x/y) - ограничение:
  `Dpi` - скаляр, поэтому ось y отбрасывается с пометкой в отчёте
  мигратора.
- `<movement speed="-1">`: `-1` = «скорость ОС», ближе всего -
  отсутствие `pointer_speed`; `speed>0` -> `PointerSpeed`.
- `<reportrate rate="500">` -> `report_rate`.

### 2.5 Что НЕ мигрируется из LGS

- `<script>` (Lua) - рантайма у Gearport нет, скрипт остаётся в профиле
  LGS как данные;
- `<signature>` - подпись исполняемых файлов LGS;
- `Images\`, `Applets\<hash>\logi.cfg` - кэш и настройки LCD-апплетов;
- `HKCU\...\Log\*`, `mobile.service_guid` - служебное;
- атрибуты `gameid`, `launchable`, `gpasupported`, `lock` - состояние LGS,
  не конфигурация кнопок;
- `shiftstate` 2/3 для клавиатуры, `shiftstate=4` для
  `Function.Keyboard` - слои G-сдвига клавиатуры LGS не имеют цели;
- `<powermode>`, `<movement acceleration>` - не моделируются.

## 3. G HUB -> Gearport

### 3.1 Формат слота

`slotId` = `<device-slug>_<control>[_<модификаторы>...]`,
`parse_slot("g502x-lightspeed_g3_m1_shifted")` ->
`("g502x-lightspeed", "g3", ["m1", "shifted"])`
(`crates/gearport-migrate/src/plan.rs`). Модификаторы (`m1`, `shifted`)
парсятся, но их семантика в план не выводится - расшифровка за рамками
WP7.

### 3.2 Слот -> `ButtonId` (таблица `SLOT_BUTTON_MAP`, 13 позиций)

| Слот | Цель | Уверенность |
|---|---|---|
| `g6`, `g7`, `g8`, `g9` | `ButtonId::G6..G9` | verified |
| `g1..g5` | UNMAPPED | нет 1:1 `ButtonId`; на G502 X это физическая кнопка поверх OS-hook-поверхности |
| `g10`, `g11` | UNMAPPED | нет 1:1 `ButtonId` |
| `scroll1`, `scroll2` | `WheelTilt/Scroll` (кандидат) | inferred; направление зависит от геометрии |
| `*_mouse_settings` | NOT-A-BINDING | карта настроек устройства, не привязка |

Слой `shifted` в целевой модели относится к `gshift_bindings` (решение
мигратора; текущий `plan` слои не выводит); `m1` без `shifted` -
обычные `bindings`.

### 3.3 Что ещё читает и не мигрирует

- `devices/known.knownList[]`: `modelId`, `baseModelId`, `type`,
  `signature` - только идентификация и проверка родства; `serialNumber`
  не читается вовсе (контракт §4.1), в плане - `sha256:8`-отпечаток;
- `battery/*` - телеметрия, не конфигурация;
- `analytics.hostId` - чувствительное поле, не читается;
- `applications.commands[]`, содержимое `cards.cards[]` вне
  `id/attribute/category/name/readOnly/arcSettings` - в белом списке
  этапа плана нет: сегодня `plan` выводит только таблицу кнопок
  (`slotId -> ButtonId`) и признак «карта в БД или на устройстве»
  (`card_in_db`); вывод действия из определения карты - следующий шаг
  контракта;
- `installed_integrations`, `integration_manager_settings`,
  `lighting_custom_palette`, `crash_reporting`, `scanned_applications`,
  маркетинговые флаги - не мигрируются.

## 4. Сводный чек-лист «маппится / не маппится»

| Область | LGS | G HUB |
|---|---|---|
| Кнопки мыши G6..G9 | `ButtonId::G6..G9` (при диверсии `0x1b04`) | `ButtonId::G6..G9`, verified |
| Кнопки мыши G1..G5, G10+ | нет 1:1 | UNMAPPED |
| Кнопки `Button1..3` | `LeftClick/RightClick/MiddleClick` | через кнопки `g1..` (нет 1:1) |
| Боковые `Back/Forward` | `Back`, `Forward` | через `g`-слоты |
| G-клавиши GPC (0x8010) | нет цели для G710 | нет цели для GPC |
| G-клавиши G710 (raw) | нет рантайм-цели (5.2) | n/a |
| Слои G-Shift мыши | `gshift_bindings` | `*_shifted` -> `gshift_bindings` |
| Скорость/DPI | `dpi_presets`, `dpi`, `pointer_speed` | `dpi`, `dpi_presets` |
| Частота опроса | `report_rate` | не в белом списке БД |
| Подсветка | `lighting.color` (только поддерживаемые) | `lighting` вне белого списка |
| Пер-апп профили | `gameApplets` -> `[apps]` + `per_app_bindings` | `applicationId` / `auto_switching` -> `[apps]` |
| Макросы | `CustomShortcut`/`Workflow`/`TypeText` | вне белого списка этапа плана |
| Lua-скрипты | нет цели | n/a |
| Батарея | n/a | не мигрируется |
| Конфликт двух источников | `ghubDevices.json` -> `detect` | `devices/known` -> `detect` |

## 5. Примеры

### 5.1 G502 X (G HUB, живой хост)

Железо (по `g502x-live-checklist.md`): G502 X LIGHTSPEED, `wpid 0x409f`,
ресивер `<REDACTED_SERIAL>` слот 1, текущий DPI 1600, батарея ~69%. `settings.db`:
1 устройство `modelId = g502x_lightspeed` (type `MOUSE`), 1 профиль
`PROFILE_NAME_DEFAULT`, 27 назначений. Вывод `tools/migrate_plan.py`
(читается как есть; `serialNumber`/`signature` -
`sha256:8`-отпечатки):

    g502x-lightspeed_g6_m1        -> ButtonId::G6 (verified)
    g502x-lightspeed_g6_m1_shifted -> ButtonId::G6 (verified) + слой gshift
    g502x-lightspeed_g7_m1        -> ButtonId::G7 (verified)
    g502x-lightspeed_g8_m1        -> ButtonId::G8 (verified)
    g502x-lightspeed_g9_m1        -> ButtonId::G9 (verified)
    g502x-lightspeed_g1..g5_m1[_shifted]   -> UNMAPPED (нет 1:1)
    g502x-lightspeed_g10_m1[_shifted], g11 -> UNMAPPED
    g502x-lightspeed_scroll1/2_m1[_shifted] -> WheelTilt/Scroll (кандидат)
    g502x-lightspeed_mouse_settings        -> NOT-A-BINDING

Что это даёт в `config.toml` (фрагмент; значения - пример формы, не
данные хоста):

```toml
[devices."<physical-key>"]
custom_name = "G502 X LIGHTSPEED"
enabled = true
dpi = { ... }              # текущий 1600 -> Dpi
dpi_presets = [ ... ]      # уровни из G HUB

[devices."<physical-key>".bindings]
G6 = "Copy"
G7 = "Paste"
G8 = "Cut"
G9 = "GShift"

[devices."<physical-key>".gshift_bindings]
G6 = "PrevTab"             # *_shifted из G HUB

[devices."<physical-key>".per_app_bindings."app:chrome"]
Back = "PrevTab"
```

Снайпер-кнопка G502 X (в терминах Gearport - `DpiShift`, `slot 4 (G5)`
по чек-листу) - слот `g5` в плане остаётся UNMAPPED: 1:1 `ButtonId`
нет, это физическая кнопка поверх OS-hook-поверхности.

### 5.2 G710 (LGS, живой хост)

Профиль `{09D92D75-...}.xml` («Профиль по умолчанию») на этом
хосте - засвидетельствованные данные LGS 9.04.49:

- 65 `<macro>`;
- `Logitech.Gaming.Keyboard`: G1..G18 в каждом из `shiftstate` 1/2/3
  (54 назначения);
- `Logitech.Gaming.Function.Keyboard`: G1..G12 в `shiftstate` 1/4 (24);
- `Logitech.Gaming.LeftHandedController`: G1..G29 в `shiftstate` 1/2/3
  (87);
- `Logitech.Gaming.Mouse`: Button1..Button8 (8);
- `Logitech.Gaming.Mouse.G300`: Button1..Button9 в `shiftstate` 1/2/3
  (27);
- `<pointer devicemodel="Logitech.Gaming.Mouse.G600">`: `reportrate=500`,
  `powermode=2`, `movement speed=-1 acceleration=1`, `dpitable` x5
  (1200/2000/3200/5000/8200; в режиме 1 включена 1200, в режиме 3 -
  400/1200/2000/3200);
- `<backlight>`: G300 (`#ff0000`-семейство по сдвигам), G710 (`#000000`,
  подсветка выключена);
- `settings.json`: `gameApplets` (`Assetto Corsa` -> `type: "never"`,
  `profile_associated_but_game_not_found`), `mainapp.autostart`.

Железо G710+ (`046d:c24d`) не отвечает ни на один запрос HID++
(`docs/specs/g710-hidpp10-ids.md` §0): G-клавиши и подсветка живут во
втором USB-интерфейсе (usage page `0xff00`), и LGS пишет их в
onboard-память - они работают и без LGS. У Gearport для G710 нет
рантайм-привязок: продукт учитывается как `hid_only`
(`openlogi-device/src/inventory/hid_only.rs`), `gearport-legacy`
декодирует его сырые репорты (3, 6, 8, 9, `0x0305`), но ничего не
писать не может.

Вывод для мигратора:

- G-клавиши G1..G12 + G-Shift LGS не маппятся в `bindings` - нет цели;
  возможно только как контекстная запись в отчёте плана;
- `reportrate`/`dpitable` G710: G-Keys и DPI-таблицы - в устройствах
  этой же LGS-группы (указатель - G600), для самой G710 в профиле нет
  `<pointer>`;
- `<backlight>` G710 (`#000000`) - не мигрируется (устройство не
  поддерживается);
- `gameApplets` -> `[apps]` + `per_app_bindings` - по общей таблице,
  но каждая игра указывает на профиль, а не на набор привязок, поэтому
  путь только через переформулировку (2.1).

Итог по G710: импорт = контекст и отчёт, не рантайм-конфигурация.
Рантайм-привязки к G-клавишам G710 появятся вместе с завершением
спецификации протокола (`g710-usbpcap-plan.md`, USBPcap-захват).

## 6. Воспроизведение проверки

    # G HUB: план только на чтение, секретные значения не раскрываются
    python tools/migrate_plan.py

    # LGS: структура профиля и назначения (только чтение)
    python tools/migrate_plan.py --lgs

    # Детекция источников (CLI, контракт §1.1)
    openlogi migrate detect --json
    openlogi migrate detect --source lgs

Примечание: `plan` для LGS в текущей реализации нет - LGS-сторона
покрыта детекцией и утилитами `tools/`; заполнение LGS-плана -
следующий шаг после настоящего документа.
