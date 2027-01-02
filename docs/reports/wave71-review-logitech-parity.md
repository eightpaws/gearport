# Wave 71, w8: logitech-parity - ревью текущего кода (только чтение)

Дата: 2027-01-02. База: `29fd6bc2`, ветка `wave71/w8` (изолированный worktree).
Роль потока: ревьюер, код не менялся. Артефакт - этот файл.

Тема раунда: паритет с поведением Logi Options+, то есть участки, где код
декларирует соответствие вендорскому клиенту (колёсо/SmartShift, профили и
переназначения по приложениям, служебные состояния устройств). Источники
намерений: `docs/CONFIGURATION.md`, `docs/DECISIONS.md`, `docs/FLOW-DESIGN.md`,
`crates/gearport-device/AGENTS.md`.

Метод: два независимых ревьюера (подсистема колеса/SmartShift; пер-апп
профили и привязки) плюс самостоятельная верификационная проход по остальным
заявленным паритетным участкам: `settings_revision` и настройочные
трансляции, `keep-OS-layout`, дедупликация низкого заряда, путь записи CLI
(`api.rs` / `Save`), индикатор lock-key, guard "удерживать Ctrl" у перехода
через край. Каждая цитата ниже перечитана в исходниках на этой базе; строки
приведены по фактическому состоянию файлов. Аудит панели G710+ сознательно не
повторяется - он закрыт в `wave70-review-g710-parity.md`.

## 1. Находки

### P1. Пресет поворотного колеса при открытом слое G-Shift пишется в глобальные привязки

Где: `crates/gearport-desktop/src/state/bindings.rs:592-614`
(`commit_thumbwheel_preset`), корень - `editing_app` схлопывает G-Shift в
`None` (`bindings.rs:77-82`):

```rust
    fn editing_app<'a>(&'a self, persistent_key: Option<&str>) -> Option<&'a str> {
        match self.layer(persistent_key)? {
            Layer::App(app) => Some(app),
            Layer::GShift => None,
        }
    }
```

`apply_thumbwheel_pair` при `app = None` пишет в маппинг устройства целиком
(`bindings.rs:179-182`):

```rust
        match app {
            Some(app) => config.set_per_app_binding(key, app, button, Some(action)),
            None => config.set_binding(key, button, Binding::Single(action)),
        }
```

В отличие от `commit_binding`, который слой учитывает явно
(`bindings.rs:411-415`: `else if gshift { config.set_gshift_binding(...) }`).
Инспектор при этом честно рисует слой G-Shift
(`features/mouse/view.rs`, `editing_app` для подписи берёт
`BindingLayer::GShift`), статус оверрайда сверяется с `gshift_overrides`
(`bindings.rs:583-585`), а кастомный выбор направления в том же инспекторе
идёт через `commit_binding` и попадает в правильный слой. Очистка
(`clear_app_bindings`, `bindings.rs:493-498`) при `app = None` чистит именно
`set_gshift_binding`, то есть запись и очистка асимметричны: очистка не убирает
того, что пресет записал.

Влияние: пользователь с открытым слоем G-Shift выбирает пресет колеса и вместо
привязки в G-Shift-слое тихо перезаписывает глобальные привязки устройства -
изменение начинает действовать во всех приложениях и на обычном слое, а
индикатор оверрайда (сверяемый с `gshift_overrides`) остаётся пустым, выбор
визуально не "прижается". Достижимо на G-series с gaming layout:
`gshift_layer_bar` рисуется для таких устройств, панель мыши рендерит
`thumbwheel_body` вне зависимости от слоя, ряд пресетов вызывает
`commit_thumbwheel_preset` (`features/mouse/inspector.rs:722-725`).

Предпосылка: устройство с G-Shift-слоем и поворотным колесом. Исправление -
передавать слой в `apply_thumbwheel_pair` и ветвить на `set_gshift_binding`
как это уже делает `commit_binding`.

### P2. Дисплейный кламп порога SmartShift течёт в запись устройства

Где: `crates/gearport-desktop/src/features/pointer/smartshift.rs:148-151,
186-190, 408-414`.

Панель нормализует пороги вне полосы 8..50 только для отображения - так заявлено
в самом файле (строки 42-45: "A device reporting a value outside the band is
normalised for display by `clamp_threshold`"), и слайдер построен на
`THRESHOLD_MIN..THRESHOLD_MAX` (строка 72). Но клик по пилюле режима собирает
новый статус из клампнутого значения (`smartshift.rs:186-190`):

```rust
                        SmartShiftStatus {
                            mode: SmartShiftMode::Ratchet,
                            auto_disengage: SmartShiftAutoDisengage::Threshold(committed),
                            ..status
                        },
```

где `committed` - результат `clamp_threshold` (строки 148-151), режущий значения
выше 50 до `THRESHOLD_MAX = 50` (строки 408-414, тест `clamp_threshold_keeps_in_band_values_and_clamps_high`
прямо фиксирует `200 -> THRESHOLD_MAX`). Контракт конфиг-типа допускает
`0x08..0xFE` ("in 0.25 turn/s steps", `gearport-core/src/config/settings.rs`,
см. также строки 1045-1049), CLI принимает порог до 255.

Влияние: пользователь, задавший порог выше 50 через CLI или правку
`config.toml`, видит в панели нормализованное 50, но любое взаимодействие с
пилюлями режимов пишет в устройство и сохраняет в `config.toml` уже 50 -
чувствительность колеса молча меняется с заданной на дефолтную полосу. То же
через `restore_threshold` при выключении "Permanent ratchet": `seated()` хранит
клампнутое значение (строки 155-163). Дисплейная нормализация не должна
попадать в write-payload. Замечу: `commit_smartshift` чинит только значения
ниже пола (`with_persistable_threshold`, `state/smartshift.rs:314-322`), верхнюю
границу не трогает.

### P2. GUI сохраняет SmartShift в config до подтверждения устройством

Где: `crates/gearport-desktop/src/state/smartshift.rs:237-250`.

```rust
        if let Some(persistent_key) = persistent_key {
            self.config.edit(|config| {
                config.set_smartshift(
                    &persistent_key,
                    gearport_core::config::SmartShift::from(status),
                );
            });
            if !self.persist_and_reload("SmartShift") {
                return events;
            }
        }
        if let Some(route) = route {
            self.send_ipc(crate::services::ipc::SetSmartShift { route, status });
        }
```

Отправка на устройство здесь fire-and-forget (комментарий там же: "the write
is fire-and-forget"), отказ обнаруживается лишь позже через подтверждающее
чтение и на сохранённый конфиг не влияет. Это нарушает инвариант агентского
пути того же решения - `gearport-agent-core/src/orchestrator/settings.rs:6-8`:

```rust
//! An online device takes a change first, so a value it refuses is never
//! saved and re-sent at every reconnect. `config.toml` then saves the change
```

Агентский `set_smartshift` (`orchestrator/settings.rs:121-127`) сперва пишет
на устройство с `?` и только потом сохраняет. CLI тоже делает правильно:
`crates/gearport-cli/src/cmd/api/persistence.rs:1` - "Stage a config edit
before hardware I/O; commit only after verified readback", `commit()` вызывается
после чтения обратно (`cli/src/cmd/api.rs:293-326` сверяет `observed.fn_lock`
с запросом и отвечает `readback_mismatch` при расхождении).

Влияние: если устройство отклонило запись (transient-ошибка, сон между
commit и записью), значение всё равно остаётся в `config.toml`; агент при
каждой реконнекте реплеит его на устройство (`hardware.rs:1402-1410`,
"SmartShift config written") и молча логирует отказ. Два writer' одного
решения применяют разную политику порядка save/write - прямой кандидат на
консолидацию по правилу single source of truth из корневого AGENTS.md.

### P2. Кнопочный ToggleSmartShift не синхронизируется с конфигом и откатывается при реконнекте

Где: `crates/gearport-agent-core/src/runtime.rs:522-535`,
`hardware.rs:779-790`, реконнект - `hardware.rs:1402-1410`.

Действие `Action::ToggleSmartShift` только переворачивает режим на устройстве:

```rust
            Action::ToggleSmartShift => {
                ...
                if let Some(target) = target {
                    info!("SmartShift toggle -> flipping wheel mode");
                    toggle_smartshift_in_background(self.access.op(&target));
```

`toggle_smartshift_in_background` (`hardware.rs:779-790`) пишет на устройство
и логирует, конфиг не трогает. При этом реконнект реплеит сохранённый
`config.toml` (`hardware.rs:1402-1410`), а тип конфига документирован как
"persisted so the agent can re-apply it when the device reconnects".

Влияние: пользователь с биндом `ToggleSmartShift` переводит колесо в
free-spin/ratchet кнопкой; после сна/разъёма/любого реконнекта агент молча
переписывает на устройство старый сохранённый режим - переключение, сделанное
кнопкой, исчезает без уведомления. Либо обновлять сохранённый SmartShift при
успешном toggle (как делает трей через `Change::Wheel`), либо документировать,
что кнопный toggle эфемерен. Сейчас ни того, ни другого.

### P2. Рукописные Windows-ключи per-апп таблиц с верхним регистром грузятся и никогда не срабатывают

Где: `crates/gearport-core/src/config/device.rs:783-784` - ключи
`per_app_bindings` голые строки без проверки регистра:

```rust
    #[serde(default, deserialize_with = "deserialize_button_maps_by_app")]
    per_app_bindings: BTreeMap<String, BTreeMap<ButtonId, Action>>,
```

Агент репортит id только в нижнем регистре
(`crates/gearport-hook/src/windows/hook.rs:65-68`: `id: path.to_lowercase()`),
матчер сравнивает строки точно и выводит exe-селектор тоже в нижнем регистре
(`gearport-core/src/app.rs:126-143`, `to_ascii_lowercase`). Для таблицы
`[apps]` регистр валидируется при загрузке (`app/aliases.rs:320-325`,
`UppercaseWindowsIdentifier`), для ключей пер-апп - нет: загрузочная валидация
знает только про префикс `app:` (`config/per_app.rs`, проверка
`undefined_app_alias`).

Влияние: рукописный ключ вида `[devices."...".per_app_bindings."C:\Tools\Foo.EXE"]`
или `"exe:Foo.exe"` успешно парсится, но никогда не матчится - тихий отказ
пер-апп профиля, ровно тот класс сбоя, ради которого для `[apps]` заведён
контроль регистра. GUI-покрытие покажет отсутствие покрытия, ошибки и
подсказки пользователь не получает. Дефект специфичен для Windows-namespace;
GUI всегда пишет ключ из наблюдаемого агентом id, так что страдает только
ручная правка конфига.

### P2. Отмена жизненных циклов кнопок при смене фокуса проверяется по всем устройствам сразу

Где: `crates/gearport-agent-core/src/orchestrator.rs:2339-2351`:

```rust
        // Only a per-app override on either side changes what a held button
        // resolves to. Without one, keep the hold: a gesture that switches
        // desktops changes the front app and must not end its own hold (#1634).
        let overridden = |app: Option<&str>| {
            app.is_some_and(|app| {
                self.config
                    .devices
                    .keys()
                    .any(|key| self.config.has_app_override(key, app))
            })
        };
        overridden(previous.as_deref()) || overridden(self.current_app.as_deref())
```

Потребатель - `gearport-agent/src/lifecycle.rs:571-574`: при `true`
вызывается `cancel_all_buttons()`.

Влияние: если пер-апп оверрей существует хотя бы у одного устройства (например
у клавиатуры), любая смена фокуса на/с этого приложения отменяет все активные
hold-жесты и макросы на других устройствах (мыши), даже если привязки именно
этого устройства ничуть не изменились. Это ломает заявленный в самом
комментарии инвариант #1634 для многоустройственных конфигов: захват остаётся
корректным, но легитимные удержания обрываются досрочно и молча. Проверка
должна сводиться к затронутым устройствам, а не ко всем ключам `config.devices`.

### P2. Переключение пер-апп плана публикуется двумя раздельными записями (узкое окно гонки)

Где: `crates/gearport-agent-core/src/orchestrator.rs:2334-2338`:

```rust
        let previous = std::mem::replace(&mut self.current_app, id);
        self.publish_hook_maps(self.hook_maps_for(self.current_device()));
        // Capture plans are app-scoped (per-app binding overlays); republish
        // them with the keyboard's effective bindings.
        self.publish_device_runtime();
```

Публикация capture-планов - отдельный асинхронный watch-канал
(`publish_capture_plans`, `orchestrator.rs:1446-1448`), а отмена старых hold
происходит ещё позже - вызывающей стороной после возврата `set_current_app`
(`lifecycle.rs:571-574`).

Влияние: в окне между записью hook-карт и реконсиляцией сессии менеджером
захвата один и тот же физический клик может обработаться рассинхронизированно:
OS-hook резолвит по привязкам нового приложения, а HID++-диспетчер дивертнутых
кнопок - ещё по старому плану (или наоборот). Состояние сходится после
реконсиляции, окно узкое, поэтому приоритет низкий; но "перехват не
переключается атомарно" - прямое следствие этой схемы публикации, и на границе
частой смены окон событие реально попадёт в окно.

## 2. Проверено и признано исправным (отрицательные результаты)

Эти участки темы прочитаны, дефектов по ним не найдено; перечисляю, чтобы
следующий раунд не тратил на них время впустую.

- `settings_revision`: трансляции повышают ревизию до запроса реконсиляции
  (`inventory/events.rs:570-582`, комментарий "Bumped before the
  reconciliation request is sent"), список источников покрывает все пять
  документированных семейств (`changes_settings`, строки 111-122: FnInversion,
  ExtendedDpi, MultiPlatform, DisableKeys, ExtendedReportRate, Backlight,
  HiResWheelRatchet). Реплей настроек из ревизии не следует.
- `keep-OS-layout`: `write/os_layout.rs:170-256` - сравнение платформ до
  записи, повторная проверка `still_wanted` непосредственно перед записью,
  обязательное чтение обратно (`UnsupportedResponse` при расхождении).
  Соответствует правилу AGENTS.md и докам (пишет только при расхождении).
- Низкий заряд: `LowBatteryWatch` (`agent-core/src/notices.rs:145-209`)
  дедуплицирует через `announced: HashSet`, заряда снимает отметку, при
  выключенных уведомлениях приём продолжается молча - спам тостами исключён,
  семантика совпадает с решнием в `DECISIONS.md` (тост Options+ 2.8).
- CLI-путь записи (`cli/src/cmd/api.rs` + `cmd/api/persistence.rs`): конфиг
  коммитится только после подтверждённого readback, ошибки различаются
  (`readback_mismatch`, `config_conflict`, `config_save_failed`...), сообщения
  `persistence: not_saved/saved` честные. Гипотеза "запись без подтверждения"
  опровергнута.
- `0x1990` (standalone light) не мёртвый путь: за ним стоит наблюдатель
  `watchers/light.rs` с семантикой Options+ ("change made on the light stands
  in for the saved value"). Упоминание в `DECISIONS.md` относится к другому
  контексту.
- Индикатор lock-key (`agent-core/src/lock_keys.rs`): состояние принадлежит
  агенту, оверлей при рестарте показывает только актуальные изменения -
  согласуется с решением "2026-10: The lock-key indicator follows Logi
  Options+ 2.8".
- Guard "удерживать Ctrl" у перехода через край реализован:
  `flow/pointer.rs:323` (`let open = !self.settings.require_modifier ||
  state.modifiers.control;`), конфиг `flow.require_modifier`
  (`core/src/config/flow.rs:274`), как в скетче `FLOW-DESIGN.md`.

## 3. Границы раунда

- Полный аудит криейта `gearport-flow` (5204 строки: транспорт, SAS,
  handoff) в этом раунде не выполнялся - бюджет делегирования исчерпан,
  вручную проверены только декларированные контракты выше.
- Пробелы панели G710+ (цели remap F1-F12, контрол disable-mirror, слои
  M1-M3) - известные, не дублируются; см. `wave70-review-g710-parity.md`.
- Код не менялся, сборка и тесты не запускались: это статическое чтение.

## 4. Сводка

| Приоритет | Count | Темы |
|---|---|---|
| P0 | 0 | - |
| P1 | 1 | пресет колеса игнорирует слой G-Shift и портит глобальные привязки |
| P2 | 6 | кламп порога в write-payload; save до подтверждения (GUI); кнопный toggle без записи в конфиг; регистр пер-апп ключей; отмена hold по всем устройствам; неатомарная публикация плана |

Главная сквозная тема находок: одно и то же решение (порядок
"сначала устройство, потом конфиг"; область действия слоя; набор затронутых
устройств) реализуется разными писателями по-разному - GUI против оркестратора
и CLI, пресет против кастома, проверка по всем устройствам против одной
устройства). По правилам корневой AGENTS.md это кандидаты на консолидацию
владельца решения (single source of truth) с guard'ом, а не локальные заплатки.