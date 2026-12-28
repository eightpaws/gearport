# G502 X: G-Shift и многоступенчатый DPI - спека WP4

Дата: 28.12.2026. Ветка `wave11/w8`, worktree `D:\work\gearport-wt\w8`.
Задача: документ (код не меняется) - чего не хватает в `binding::gaming`
и в фичах мыши (панель мыши, слои биндов, окно), чтобы G-Shift и
многоступенчатый DPI работали как в G HUB; план реализации и тесты
на фикстуре `g502-x-lightspeed-001`.

Зона задачи:

- `crates/openlogi-core/src/binding/gaming.rs` (`GamingLayout`, `Slot`,
  `GamingButtons`), `binding::{action, value, defaults, button}`;
- `crates/openlogi-agent-core`: `capture_plan` (хост-режим, G-Shift-
  слой), `watchers/gesture/dispatch` (`start_gshift`/`end_gshift`),
  `dpi` (`DpiCycles`/`DpiCycleState`), `runtime` (`HeldDpiShifts`),
  `orchestrator::rebuild_dpi_cycles`;
- `crates/openlogi-desktop/src/features/mouse` (`view.rs`,
  `inspector.rs`, `app/detail.rs::gshift_layer_bar`) и
  `features/pointer/dpi.rs`;
- фикстуры: `fixtures/devices/g502-x-lightspeed-001/` (7 кейсов,
  включая `feature-table` и `dpi-info`), `fixtures/README.md`
  § «g502-x-lightspeed-001»;
- тесты: `crates/openlogi-fixture` (`CassetteReplay`, `load_fixture`),
  `crates/gearport-qa` (`trace_fixture`).

## 1. Что уже есть (проверено по коду)

### 1.1. Модели

- `G502_X_LIGHTSPEED`: `model_keys ["0409f", "1409f"]`, 11 слотов
  `0x8110` (`gaming.rs:129-147`): Left/Right/Middle/Back/Forward -
  `native` (хост-режим не нужен), G6 - `Slot::stock(G6,
  Action::DpiShift)` (снайпер, слот 4), G7/G8 -
  `PreviousDpiPreset`/`NextDpiPreset`, G9 - `None`, оба боковых
  tilt - `silent`. `stock_dpi_presets = [800, 1200, 1600, 2400, 3200]`;
  дефолтный уровень - третий (1600), зафиксировано только в
  док-комментарии `gaming.rs:127-128`.
- `G502_LIGHTSPEED` (`0407f/1407f/2407f`) и `G903_LIGHTSPEED`
  (`04087`) - свои лестницы `[400, 800, 1600, 3200, 6400]`.
- `GamingButtons::for_device` (`gaming.rs:182-194`): дампленная модель
  отвечает без опроса; иначе `Standard` только при
  `Capabilities::no_button_diversion`.

### 1.2. G-Shift - что работает

- `Action::GShift` - «G-Shift (Hold)» (`action.rs:333`), `is_held`
  (`action.rs:562-565`); слой выбирается только
  `Binding::Single(GShift)` (`value.rs:204-206`).
- Конфиг: `gshift_bindings: BTreeMap<ButtonId, Action>`
  (`config/device.rs:397`), `gshift_overrides` / `set_gshift_binding`
  / `uses_gshift` (`config/per_device.rs:519-554`).
- Агент: `shift_bindings_for` (`capture_plan.rs:293-301`) и
  `DispatchPlan::shift_bindings` (`capture_plan.rs:89`);
  `InputDispatcher::start_gshift/end_gshift`
  (`watchers/gesture/dispatch.rs:149-172`) держат `shift_held` и
  публикуют его в `HookMaps::shift_held` (`runtime/hook.rs:59-63`), а
  `HookMaps::shift_binding` (`runtime/hook.rs:66-97`) подменяет
  привязку выбранного устройства, пока слой держат.
- Хост-режим (тесты `capture_plan`):
  `gshift_captures_every_remappable_button` (строка ~676) и
  `mouse_capture_opt_out_keeps_standard_buttons_native_under_gshift`
  (строка ~697) - при `Binding::Single(GShift)` все переназначаемые
  слоты уходят в `SlotRoute::Captured` (при `capture_mouse_events =
  true`), а `Left/Right` остаются `Native`; при
  `capture_mouse_events = false` отмена G-Shift оставляет стандартные
  кнопки `Native`.
- Desktop: `BindingLayer::{Normal, GShift}`
  (`state/bindings.rs:185-192`), переключатель слоя над панелью мыши
  (`app/detail.rs:310-356`, `gshift_layer_bar`), правка
  `gshift_bindings` через `commit_binding`
  (`state/bindings.rs:407-408`); для не-дампленных моделей слой
  недоступен (`detail.rs:313`: `current_gaming_layout().is_none()`).
- `Action::DpiShift` - «DPI Shift (Hold)» (`action.rs:382`), нижний
  пресет; `HeldDpiShifts` (`runtime.rs:616-681`) держит его как
  «min-пресет + возврат» - см. 2.4.

### 1.3. Многоступенчатый DPI - что работает

- `DpiCycleState` (`agent-core/src/dpi.rs:112-235`): `presets:
  Vec<Dpi>`, `index`, `current`, `committed`, `before_shift`,
  `capabilities`; `cycle` (с зацикливанием), `step_up`/`step_down`
  (без зацикливания), `step_up_from`/`step_down_from` (от чтения
  датчика, строки 172-192), `lowest()`, `reapplied` - лестница уже
  многоступенчатая.
- `DpiCycles::target_for_shift` (`dpi.rs:31-35`): цель `DpiShift` -
  `lowest()`.
- `Action::NextDpiPreset`/`PreviousDpiPreset` (`action.rs:223-226`);
  штатные привязки G502 X - G7/G8 (тест `capture_plan`
  `an_untouched_g_button_keeps_its_stock_action_in_host_mode`, строка
  ~657).
- Конфиг: `DeviceConfig::dpi_presets: Vec<Dpi>`
  (`config/device.rs:270-273`, десериализатор `deserialize_dpi_presets`),
  `Config::dpi_presets(device_key)` (`per_device.rs:115-119`);
  `rebuild_dpi_cycles` (`orchestrator.rs:1454-1506`): лестница берётся
  из конфига, иначе из `GamingLayout::stock_dpi_presets`; `index` -
  `same_presets` → `nearest.unwrap_or(0)`.
- IPC: `set_dpi(route, dpi)` и `read_dpi(route)`
  (`openlogi-ipc/src/ipc.rs:1013, 1022`); запись
  `openlogi-device/src/write/dpi.rs` (`set_dpi`, `set_dpi_on`,
  `get_dpi_info`); `0x2202` Extended Adjustable DPI есть в таблице
  фич G502 X (`fixtures/.../feature-table.json`).
- Desktop: `DpiPanel` + `PresetChip` + `add_preset_chip`
  (`features/pointer/dpi.rs:175-239, 350-386`) - добавление/удаление
  пресетов живёт в панели Pointer, не в панели мыши.

## 2. Чего не хватает (разрывы)

### 2.1. `binding::gaming`: нет описания G-Shift-слоя на уровне модели

- В `GamingLayout` нет ни одного поля для G-Shift-слоя: ни
  «какая кнопка держит слой» (`GShift`-кнопка), ни «что делают
  остальные кнопки в слое на этой модели». `Slot` имеет `host_silent`
  и `stock`, но не слой. Тест #4 волны C-w8 фиксирует ровно это:
  `GShift` никогда не является стоковой функцией дампленных
  раскладок (`gaming.rs:579-600`).
- Следствие: слой G-Shift на G502 X / G502 LS / G903 - чисто
  пользовательская привязка; «заводская» логика «снайпер = сниженная
  DPI» продублирована только в тесте-фиксаторе и в дефолтах, а не в
  таблице модели.

### 2.2. `binding::gaming`: нет `default_dpi_index`

- «Третий уровень (1600)» - только док-комментарий
  (`gaming.rs:127-128`); в `GamingLayout` нет поля «дефолтная
  ступень», а `rebuild_dpi_cycles` стартует с `presets[0]` при
  отсутствии сохранённого `committed` (`orchestrator.rs:1494`, ветка
  `nearest.unwrap_or(0)`). Тест C-w8 #7 фиксирует данные лестницы, но
  не поведение агента.

### 2.3. Фичи мыши (UI): G-Shift работает не на всех мышах

- `gshift_layer_bar` (`detail.rs:310-313`) рисуется только при
  `current_gaming_layout().is_some()` и `current_device_is_persistent()`:
  для не-дампленных G-моделей (даже с G-клавишами) слой не
  открывается, хотя конфиг (`gshift_bindings`) и агент его понимают.
- В панели мыши (`features/mouse/view.rs:64-72`,
  `view.rs:148-151`, `held_actions`/`extra_actions`): `Action::GShift`
  предлагается пикеру только при `current_gaming_layout().is_some() &&
  BindingLayer::Normal`; для моделей без дампленной раскладки
  `GShift` в пикере нет. `Action::DpiShift` - в каталоге всегда.
  Пресеты лестницы редактируются только в `features/pointer/dpi.rs`.
- `ButtonId::DpiToggle` (`binding/button.rs:53-54`) - «DPI cycle»; в
  инспекторе мыши (`features/mouse/inspector.rs:265`) он доступен
  только при `capabilities.dpi_gestures` (`0x1b04`); у G502 X
  `0x1b04` нет (`fixtures/README.md:261`: «It has no `0x1b04`») →
  `dpi_gestures = false` → путь «переключить DPI» для G502 X не
  виден, хотя `set_dpi` работает.

### 2.4. Агент: нет «многоступенчатого» удержания поверх пресетов

- `HeldDpiShifts::start` (`runtime.rs:616-681`) пишет `low` (из
  `target_for_shift` = `lowest()`) и по отпуску возвращает
  `current` или `before`; в `DpiCycles` нет «целевого уровня
  удержания» по модели - только `min`/`index`. Как следствие
  `Action::DpiShift` - всегда `min`; «удержать N-й уровень»
  (например, снайпер G502 X: 1600 → 3200, а не 800) не выражено.

### 2.5. Фикстура: нет кейсов для G-Shift/записи

- `fixtures/devices/g502-x-lightspeed-001/` даёт `feature-table`
  (включая `0x2202` и `0x8110`), `dpi-info` (чтение 1600, 9 сегментов
  100-44000) и др., но не проверяет запись (`set_dpi`), `0x8110`
  слот-спай, хост-режим и `0x8100` (`fixtures/README.md:265`: «This
  capture does not verify setting writes, the button spy, onboard
  memory, or reconnects»). Для тестов G-Shift/лестницы нечего
  проигрывать.
- В кассете `0x8110` появляется только как запись в
  `feature-table`; спай-сессий (`get`/`set`/`clear`, хост-режим)
  в кассете нет ни одной записи.

## 3. План реализации

### 3.1. Данные (openlogi-core, `binding::gaming`)

1. Дать `GamingLayout` поле `default_dpi_index: usize` (или метод
   `default_dpi()`) - единственный владелец «дефолтной
   ступени» (для G502 X = 2, т.е. 1600), чтобы `rebuild_dpi_cycles`
   стартовал с неё, а не с `nearest.unwrap_or(0)`
   (`orchestrator.rs:1494`).
2. `GShift` в стоковые слоты не вводить - оставить как есть (тест
   C-w8 #4): слой остаётся пользовательской привязкой.

### 3.2. Удержание (agent-core)

3. В `DpiCycles`/`DpiCycleState` добавить «целевой уровень удержания»
   (по умолчанию `lowest()`), чтобы `target_for_shift` читал его, а
   не `lowest()` жёстко; источник - конфиг устройства или дефолт
   модели.
4. `HeldDpiShifts` не менять - возврат (`restore`) уже есть.

### 3.3. UI (openlogi-desktop)

5. `gshift_layer_bar` - не требовать `current_gaming_layout()` для
   устройств с уже настроенным G-Shift: показывать бар при
   `current_device_is_persistent()` и (настройках G-Shift ИЛИ
   `capabilities` с G-клавишами), т.е. по `uses_gshift`
   (`per_device.rs:546-554`) и фактическим `gshift_bindings`.
6. В панель мыши - те же `PresetChip`-пресеты лестницы, что в
   `features/pointer/dpi.rs:175-239`, чтобы многоступенчатый DPI
   редактировался в одному месте.
7. `DpiToggle` - не требовать `dpi_gestures`, если `0x2202`
   поддерживается: показывать кнопку «DPI», если устройство
   отвечает `0x2202` (или `0x2201`), - точность по
   `Capabilities` - на плане реализации.

### 3.4. IPC: не нужен

8. `set_dpi`/`read_dpi` уже есть (`ipc.rs:1013, 1022`). Новых методов
   не вводить; если потенциально появится «выбор номера ступени» -
   только ДОБАВЛЕНИЕМ в конец сервиса и с `PROTOCOL_VERSION`
   (`crates/openlogi-ipc/AGENTS.md`).

### 3.5. Тесты

9. Юнит (openlogi-core, `gaming.rs` после 3.1.1):
   `default_dpi_index` на всех дампленных раскладках (порядок
   возрастания уже есть в `every_dumped_layout_carries_an_ordered_dpi_ladder`)
   + новый тест на значение по умолчанию у G502_X.
10. Юнит (agent-core): `rebuild_dpi_cycles` стартует с
    `default_dpi_index` при пустом `committed` (сейчас
    `nearest.unwrap_or(0)` - `orchestrator.rs:1494`).
11. Фикстура (`fixtures/devices/g502-x-lightspeed-001`):
    - кейс `dpi-write` - запись `0x2202 set_dpi`
      (`openlogi-device/src/write/dpi.rs::set_dpi`), проигрывание
      через `openlogi-fixture` `CassetteReplay` +
      `gearport-qa::trace_fixture` (`load_fixture`);
    - кейс `mouse-buttons-spy` - `0x8110` на `channel: target`,
      `device-1`: слот-спай `get`/`set`/`clear` (хост-режим);
    - правка `fixtures/README.md` (сейчас «seven cases»; после
      добавлений - «nine cases»);
12. Регресс на `capture_plan` (уже есть, не дублировать):
    `gshift_captures_every_remappable_button`,
    `mouse_capture_opt_out_keeps_standard_buttons_native_under_gshift`
    - при `capture_mouse_events = false` нативные слоты (Middle/Back/
    Forward) остаются `Native`, G-кнопки - `Captured`.

## 4. Критерии приёмки

- `cargo test -p openlogi-core binding::gaming` - зелёный (слоты,
  `default_dpi_index`, лестницы).
- `cargo test -p gearport-qa` + новый `CassetteReplay`-тест на
  `g502-x-lightspeed-001` (`set_dpi`, `0x8110`) - зелёный.
- `cargo test -p openlogi-agent-core`: `gshift_captures_every_
  remappable_button`, `a_reapplied_dpi_is_what_a_shift_returns_to`,
  `step_stops_at_both_ends...` - зелёные.
- UI: бар G-Shift и пресеты лестницы видны и для не-дампленной G
  - модели с `gshift_bindings`; `DpiToggle` доступен по `0x2202`.
- IPC: без изменений формы (п. 3.4).

## 5. Ссылки

- `docs/specs/g502x-live-checklist.md` - живая ручная проверка
  (C547, слот 1, батарея 69%).
- `docs/reports/72h-C-w8.md` - тесты G502 X (22 зелёных), «Чего нет
  в коде» - источник 2.1/2.2.
- `fixtures/README.md:259-265` - что фиксирует кассета и чего в ней
  нет.
- `crates/openlogi-ipc/AGENTS.md` - правила для `set_dpi`-подобных
  добавлений.