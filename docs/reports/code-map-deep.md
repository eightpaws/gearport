# Глубокая карта: gearport-core/config и gearport-hidpp/feature

Срез: мастер `fe60c43f`, 27.12.2026. Продолжение `docs/GEARPORT-CODE-MAP.md`.

---

# Часть 1. `crates/gearport-core/src/config` (28 148 LOC в крейте)

Корень модуля: `src/config.rs` (реэкспорты, `SCHEMA_VERSION`, структура `Config`);
каталог `src/config/` — 16 файлов + `tests/`.

## 1.1 Файлы и содержимое

| Файл | LOC | Назначение | Публичные типы | Ключевые функции |
|---|---:|---|---|---|
| `../config.rs` (корень) | ~590 | Точка входа модуля: `SCHEMA_VERSION = 11`, `struct Config`, реэкспорт подмодулей | `Config`, `SCHEMA_VERSION` | `Config::default()`; док-блок версии 1–11 описывает каждое изменение схемы |
| `config/device.rs` | ~1000 | Пер-у窃取альная конфигурация | `DeviceIdentity`, `LinkConfig`, `LinkOverrides`, `DeviceConfig`, `DisableKey` | `effective_dpi()`, `effective_lighting()`, `effective_smartshift()`, `holds_settings()`, `without_unit_identifiers()` |
| `config/file.rs` | ~540 | Загрузка/сохранение с ревизиями, блокировкой, бэкапами, сохранением комментариев | `ConfigFile`, `ConfigError` | `ConfigFile::load_or_default()`, `load_from_path()`, `reload()`, `save()`, `revision()`; `Config::load_or_default()`, `save_atomic()`, `save_to_path()` |
| `config/migrate.rs` | ~275 | Pass-миграции старых схем | — (методы `Config`) | `migrate_owner_locked_gestatures()` (≤3), `migrate_transport_scoped_keys()` (≤4), `migrate_thumbwheel_native_direction()` (≤6) |
| `config/settings.rs` | ~1130 | Глобальные настройки и枚举ы ВСЕХ настроечных величин | `AppSettings` (24 поля: `launch_at_login`, `check_for_updates`, `update_channel`, `show_in_menu_bar`, `capture_mouse_events`, `smooth_scroll`, `vertical_scroll_sensitivity`, `momentum_scrolling`, `app_icon`, `auto_download_assets`, `asset_source`, `language`, `thumbwheel_sensitivity`, `appearance`, `ui_scale`, `device_view_mode`, `theme_light/dark`, `ui_radius`, `mouse_profile_target`, `low_battery_notifications`, `lock_key_notifications`, `animate_desktop_switch`), `Appearance`, `UiScale`, `DeviceViewMode`, `AppIcon`, `AssetSourcePreference`, `MouseProfileTarget`, `GlideShape`, `VerticalScrollSensitivity`, `ThumbwheelSensitivity`, `MomentumScrolling`, `MomentumParams`, `Lighting`, `LightSettings`, `CameraControls`, `CameraStreamMode`, `SmartShift`, `OnboardMemory`, `GKeyOwner`, `GamingKeyMode`, `ScrollResolution`, `WheelMode` | `AppSettings::is_default()`, `SmartShift::accepts_auto_disengage()`, `LightSettings::resolve()` |
| `config/per_device.rs` | ~780 | Методы `Config` для чтения/записи пер-девайсных настроек | — (методы `Config`) | `stored_bindings()`, `set_binding()`, `set_dpi()`, `set_lighting()`, `set_smartshift()`, `set_report_rate()`, `set_disabled_keys()`, `set_onboard_memory()`, `set_gaming_key_mode()`, `camera_*`, `keypad_pages()`, `set_device_enabled()`, +~70 др. |
| `config/per_app.rs` | ~160 | Пер-аппликейшн оверрайды (`app:<alias>`) | — (методы `Config`) | `effective_bindings()`, `set_per_app_binding()`, `app_profiles()`, `remove_app_profile()`, `app_profile_for()` |
| `config/identity.rs` | ~1100 | Ключи устройств в конфиге: `unit:…`, `receiver:…`, `direct:…` | — (функции) | `canonical_device_key()`, `config_key()`, `resolve_device_key()`, `adopt_route()`, `fold()` (используется миграцией v4) |
| `config/flow.rs` | ~470 | Кросс-машинный Flow (v11) | `FlowConfig`, `FlowPublicKey`, `FlowPeerName`, `FlowHostSlot`, `FlowPeer`, `FlowEdge`, `Layout`, `FlowLayout`, `Device`, `FlowConfigParts`, `FlowConfigError`, `SELF_CHANNEL`, `MAX_HOSTS` | `FlowConfig::is_default()`, `peer_slot()`, `layout()`, `into_parts()` |
| `config/key_trigger.rs` | ~140 | Клавиатурный триггер (`KeyTrigger`) и `KeyboardConfig` | `KeyModifiers`, `KeyTrigger`, `KeyboardConfig`, `ParseTriggerError` | `KeyTrigger::is_empty()`; парсинг из строки |
| `config/edit.rs` | ~250 (feature `fs`) | Инкрементальное редактирование конфига | `ConfigEdit`, `DeviceEdit`, `DeviceSetting`, `DeviceEditError` | `ConfigEdit::load()/config()/config_mut()/commit()` |
| `config/revision.rs` | ~25 | Ревизия файла как хэш содержимого | `ConfigRevision` | `ConfigRevision::of()` |
| `config/function_key.rs` | ~180 | F-клавиши с Fn-инверсией | `FunctionKey` | `from_keycode()`, `from_name()`, `nth_f()` |
| `config/gestures.rs` | ~180 | Хелперы режимов жестов | — | `set_gesture_mode()`, `set_gesture_direction()`, `is_gesture_mode()`, `gesture_mode_buttons()` |
| `config/wheel_hold.rs` | ~70 | Wheel-hold биндинги (`wheel = "HorizontalScroll"`) | — | `is_wheel_hold()`, `set_wheel_hold()` |
| `config/button_map.rs` | ~80 | Служебный маппинг кнопок | — | — |
| `config/tests.rs` + `config/tests/` | — | Тесты под `#[cfg(all(test, feature = "fs"))]` | — | используют `resolve_symlinks`, `backup_existing_config`, `config_backup_path` |

Feature-гейт: `fs` (чтение/запись файла) отделяет `file.rs`, `edit.rs` и часть
миграций от ядра; чистые модели (`Config`, `DeviceConfig`, `settings`) доступны всегда.

## 1.2 Схема `config.toml` (версия 11)

```toml
schema_version = 11

[app_settings]          # AppSettings: см. 1.1
launch_at_login = true
language = "ru"
ui_scale = "medium"
# ... 24 поля

selected_device = "unit:6be9d300"   # ключ активного устройства

[flow]                  # v11: кросс-машинный хендофф
# peers, hosts, layout

[devices."unit:6be9d300"]           # BTreeMap<String, DeviceConfig>
enabled = true
custom_name = "MX Master 3S"
bindings = { ... }                   # BTreeMap<ButtonId, Binding>
per_app_bindings = { "app:code" = { ... } }
action_ring = { ... }
dpi_presets = [ ... ]
lighting = { ... }
smartshift = { ... }
disabled_keys = [ ... ]
onboard_memory = { ... }
host_switch_targets = [ ... ]
links = { ... }

[keyboard]              # KeyboardConfig (key_trigger.rs)

[apps.name]             #	alphaс-таблица: app:<alias> -> имена процессов (AppAliases)
```

`Config` отвергает неизвестные поля (`#[serde(deny_unknown_fields)]`);
ключи устройств — `unit:…`, `receiver:…`, `direct:…` (см. `identity.rs`).

## 1.3 Миграции версий (конвейер в `file.rs::parse_config`)

1. Читается только заголовок `ConfigHeader { schema_version }`.
2. Версии `0` и `> SCHEMA_VERSION(11)` → `ConfigError::UnsupportedSchemaVersion`; ноль/NOWAY никогда не мигрируются молча.
3. `reject_obsolete_fields`: `button_bindings`/`gesture_bindings` при версии > 1, `gesture_owner` при > 3 → `ObsoleteField` (жёсткая ошибка вместо тихой потери).
4. Парсинг `Config`, затем прогон pass-миграций по порядку изменённых версий:

| Version | Pass | Файл | Что делает |
|---|---|---|---|
| ≤ 3 | `migrate_owner_locked_gestures()` | `migrate.rs` | Снимает owner-lock жестов: каждый не-владелец понижается до `Binding::Single`, карта жеста уходит в `disabled_gestures`, владелец получает курсовой жест; `gesture_owner` больше не сериализуется |
| ≤ 4 | `migrate_transport_scoped_keys()` | `migrate.rs` | `direct:<vid>:<pid>:<identity>` → голое `<identity>`; маршрут сохраняется в `links`; дубликаты сворачиваются `identity::fold`; переписываются `selected_device` и `host_switch_targets` |
| ≤ 6 | `migrate_thumbwheel_native_direction()` | `migrate.rs` | Нормализует дефолты направления тумвелла v7 (инвертирует явные старые пары в device- и per-app-профилях) |
| все | `repair_duplicate_routes()` + проверка `[apps]` | `file.rs`/`config.rs` | Дедупликация маршрутов; `app:<alias>` без алиаса в `[apps]` → `UndefinedAppAlias` |

5. `config.schema_version = SCHEMA_VERSION` — файл считается текущим.

Атлас безопасности записи (`file.rs`):
- конфликт-детекция: сравнивается содержимое файла при `load` и при `save` (`ConfigError::Conflict`);
- sidecar-ло `config.toml.lock` (`try_lock`, без блокировки);
- атомарная запись (`atomic_write_file`, 0600 на unix);
- бэкапы: один раз на процесс `.backup.1..5` (ротация), плюс `.v<версия>.bak` — копия ПРЕ-миграционного файла, пишется только при миграции и сбрасывается лишь после успешного сохранения;
- комментарии/формат сохраняются через `toml_edit` (`render_config`/`reconcile_*`).

---

# Часть 2. `crates/gearport-hidpp/src/feature` (65 файлов, 19 568 LOC)

## 2.1 Механизм регистрации

Корень: `src/feature.rs` — два трейта:

| Трейт | Назначение |
|---|---|
| `Feature: Any + Send + Sync` | маркерная база любой фичи |
| `CreatableFeature: Feature` | константы `ID: u16` и `STARTING_VERSION: u8` + `new(chan, device_index, feature_index)` — способ автосоздания |
| `EmittingFeature<T>` | фича с событийным каналом (`listen()`) |
| `DecodeEvent` (crate-приватный) | декодирование C2-событов без ручных слушателей |

Реестр: `src/feature/registry.rs`.
- `KNOWN_FEATURES: LazyLock<HashMap<u16, KnownFeature>>` строится макросом `known_features!`.
- Строка вида `0x1300 "LedControl" => LedControlFeature` регистрирует дефолтный слушок; `0x0002 "FeatureInfo"` — только имя без слушка.
- Каждая строка с `=>` на этапе КОМПИЛЯЦИИ сверяет `<Impl>::ID == literal` — опечатка в ID невозможна (`const assert!`).
- Одна строка может неск. слушков (неск. версий одной фичи): `0x8070 "ColorLedEffects" => ColorLedEffectsFeature, ColorLedEffectsV1Feature`.
- API: `lookup(feature_id)`, `lookup_version(feature_id, feature_version)`.

Жизненный цикл устройства: `src/device.rs::enumerate_features()` читает таблицу
`FeatureSet` (0x0001) → для каждой пары `(id, version)` зовёт
`registry::lookup_version()` → `producer()` создаёт `Arc<dyn Feature>` и кладёт
в `HashMap<TypeId, Arc<dyn Feature>>`; доступ — `device.get_feature::<F>()`
(даункаст по `TypeId`). Фича без слушка в реестре просто пропускается.

Шаблон регистрации новой фичи:
1. `src/feature/<имя>.rs`: `pub struct <Имя>Feature`, `impl Feature`, `impl CreatableFeature` с `const ID`/`STARTING_VERSION`.
2. Строка в `known_features!` в `registry.rs`.
3. При необходимости — подкаталог `<имя>/` с `event.rs`, `types.rs`, `tests.rs`.

## 2.2 Реестр: ID и слушки

Источники `registry.rs` (строки `#` слушок есть; `b` — только имя):

| ID | Имя | Реестр | Файл |
|---:|---|---|---|
| 0x0000 | Root | # | `root.rs` |
| 0x0001 | FeatureSet | # | `feature_set.rs` |
| 0x0002 | FeatureInfo | b | — |
| 0x0003 | DeviceInformation | # | `device_information.rs` |
| 0x0004 | UnitId | b | — |
| 0x0005 | DeviceTypeAndName | # | `device_type_and_name.rs` |
| 0x0006 | DeviceGroups | b | — |
| 0x0007 | DeviceFriendlyName | # | `device_friendly_name.rs` |
| 0x0008 | KeepAlive | b | — |
| 0x0020–0x0030 | ConfigChange, UniqueRandomId, TargetSoftware | b | — |
| 0x0080–0x00d1 | WirelessSignalStrength, Dfu* (5), Dfu, DfuResumable | b | — |
| 0x1000 | BatteryStatus | # | `battery_status.rs` |
| 0x1001 | BatteryVoltage | # | `battery_voltage.rs` |
| 0x1004 | UnifiedBattery | # | `unified_battery.rs` |
| 0x1010 | ChargingControl | b | — |
| 0x1300 | LedControl | # | `led_control.rs` (+`led_control/`) |
| 0x1800–0x1806 | GenericTest, DeviceReset, OobState, ConfigDeviceProps | b | — |
| 0x1814 | ChangeHost | # | `change_host.rs` |
| 0x1815 | HostsInfo | # | `hosts_info.rs` |
| 0x1981/0x1982/0x1983 | Backlight1/2/3 | # (только 1982) | `backlight.rs` |
| 0x1990 | Illumination | # | `illumination.rs` (+`illumination/`) |
| 0x19b0 | HapticFeedback | # (реверс-инж., Solaar+MX Master 4) | `haptic_feedback.rs` |
| 0x19c0 | ForceSensingButton | # (реверс-инж., не док-ментация Logitech) | `force_sensing_button.rs` |
| 0x1a00/0x1a01 | PresenterControl, Sensor3D | b | — |
| 0x1b00–0x1b04 | ReprogControls1–5 | # (только 0x1b04 = v6 «SpecialKeysMseButtons») | `reprog_controls.rs` (+`reprog_controls/`: `control_ids.rs`, `task_ids.rs`, `event.rs`) |
| 0x1bc0 | ReportHidUsages | b | — |
| 0x1c00 | PersistentRemappableAction | # | `persistent_remappable_action.rs` |
| 0x1d4b | WirelessDeviceStatus | # | `wireless_device_status.rs` |
| 0x1df0 | RemainingPairings | b | — |
| 0x1f20 | AdcMeasurement | # | `adc_measurement.rs` |
| 0x2001–0x2251 | Swap/PointerAxes/SensorAngle/SurfaceTuning/XyStats/WheelStats | b | — |
| 0x2100 | VerticalScrolling | # | `vertical_scrolling.rs` |
| 0x2110 | SmartShiftWheel | # | `smartshift.rs` |
| 0x2111 | SmartShiftWheelEnhanced | # | `smartshift_enhanced.rs` |
| 0x2121 | HiResWheel | # | `hires_wheel.rs` |
| 0x2130 | RatchetWheel | b | — |
| 0x2150 | Thumbwheel | # | `thumbwheel.rs` |
| 0x2200 | MousePointer | # | `mouse_pointer.rs` |
| 0x2201 | AdjustableDpi | # | `adjustable_dpi.rs` |
| 0x2202 | ExtendedAdjustableDpi | # | `extended_dpi.rs` (+`extended_dpi/`) |
| 0x2205 | PointerMotionScaling | # (8.8 fixed-point) | `pointer_motion_scaling.rs` |
| 0x2400 | HybridTrackingEngine | b | — |
| 0x40a0/0x40a2/0x40a3 | FnInversion(+2 варианта) | # (3 импл.) | `fn_inversion.rs` |
| 0x4220 | LockKeyState | # (реверс-инж.) | `lock_key_state.rs` |
| 0x4301 | SolarKeyboardDashboard | # | `solar_dashboard.rs` |
| 0x4520 | KeyboardLayout | b | — |
| 0x4521 | DisableKeys | # | `disable_keys.rs` |
| 0x4522 | DisableKeysByUsage | # | `disable_keys_by_usage.rs` |
| 0x4530 | DualPlatform | # | `dual_platform.rs` |
| 0x4531 | MultiPlatform | # | `multi_platform.rs` |
| 0x4540 | KeyboardInternationalLayouts | b | — |
| 0x4600 | Crown | # | `crown.rs` (+`crown/`: `event.rs`) |
| 0x6010–0x6040 | Touchpad* (реверс-инж. тачпады) | b | — |
| 0x6100 | TouchpadRawXy | # | `touchpad_raw_xy.rs` |
| 0x6110 | TouchMouseRawTouchPoints | # | `touch_mouse_raw.rs` |
| 0x6120 | BtTouchMouseSettings | b | — |
| 0x6500 | Gestures1 | b | — |
| 0x6501 | Gestures2 | # (только discover, MX Master 2S и старше) | `gestures2.rs` |
| 0x8010 | GamingGKeys | # (нет публичной док-ти, реверс-инж.) | `gaming_g_keys.rs` |
| 0x8020 | GamingMKeys | b — файл есть, слушок НЕ зарегистрирован (decode-only) | `gaming_m_keys.rs` |
| 0x8030 | MacroRecord | b — то же (реверс-инж. события) | `macro_record.rs` |
| 0x8040 | BrightnessControl | # | `brightness_control.rs` |
| 0x8060 | AdjustableReportRate | # (legacy) | `report_rate.rs` |
| 0x8061 | ExtendedAdjustableReportRate | # | `extended_report_rate.rs` |
| 0x8070 | ColorLedEffects | # (2 импл.: V1 + v7) | `color_led_effects.rs` (+`color_led_effects/`: `event.rs`, `types.rs`) |
| 0x8071 | RgbEffects | # | `rgb_effects.rs` (+`rgb_effects/`) |
| 0x8080 | PerKeyLighting | b | — |
| 0x8081 | PerKeyLighting2 | # | `per_key_lighting.rs` (+`per_key_lighting/`) |
| 0x8090 | ModeStatus | # | `mode_status.rs` |
| 0x8100 | OnboardProfiles | # (реверс-инж., Никогда не пишет flash) | `onboard_profiles.rs` |
| 0x8110 | MouseButtonFilter (MouseButtonSpy) | # (реверс-инж., G502 LS) | `mouse_button_spy.rs` |
| 0x8111/0x8120/0x8123 | Latency/GamingAttachments/ForceFeedback | b | — |
| 0x8300 | Sidetone | # (аудио; G535, G733) | `sidetone.rs` (+`sidetone/`) |
| 0x8310 | Equalizer | # (v2, эквалайзер + шумоподавление микро) | `equalizer.rs` (+`equalizer/`) |
| 0x8320 | HeadsetOut | b | — |

Всего в реестре 115 ID, из них 55 со слушками (60 строк `=>`, у части по 2 импл.);
59 ID без слушка. Файлы `gaming_m_keys.rs` и `macro_record.rs` не зарегистрированы
в слушателях — только коэффициенты для декодирования событий.

## 2.3 Замечания для новых фич

- Никогда не дублировать существующий ID: `known_features!` сломается на `const assert!`, если ID уже есть; новый ID — новая строка.
- Реверс-инж. флаги обязательны там, где нет публичного док-та Logitech (см. `force_sensing_button`, `lock_key_state`, `mouse_button_spy` — с пометками в доках).
- События — через `DecodeEvent`/`EventSource`, не через ручные слушатели.
- Тесты — в подкаталоге `<имя>/tests.rs` или `#[cfg(test)]` в файле.