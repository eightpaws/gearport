# wave37 - второй прогон ревью (ревьюерам)

Дата: 29.12.2026 (RTZ 2, UTC+03). Worktree: `D:\work\gearport-wt\w8`,
ветка `wave38/w8`, хед `65da99cd` (`docs: fix game-mode frame wording and
relative build paths (wave36 review)`). База сравнения: `fa1ee02d`
(конец волны 37). Состав волны: `fa1ee02d..65da99cd`, 64 файла,
+2554/-188; ветки слияния: `wave37/w1..w7` -> `wave37` -> `w8`.

Ревью критерии: паники, ошибки JSON-схем, ложные утверждения, регрессии.
Сборка и тесты только `D:\work\gearport\cargo-msvc.cmd`. Код не менялся.

## Итог

**Critical/High дефектов не найдено.** Все изменения волны 37 проверены
и не противоречат текущему коду и утверждениям отчётов.

| Область | Файлы | Вердикт |
|---|---|---|
| Guard: `version` журнала v wings | `cmd/guard.rs` | без замечаний |
| `mic list --json` | `cmd/mic.rs` | без замечаний |
| `receiver slots`: проблемы и подсказка | `cmd/receiver.rs` | без замечаний |
| Advice UI: поиск, фильтры, ссылки, анимация | `features/advice.rs`, `app.rs`, `features/inspector.rs`, `ui/components.rs` | без замечаний |
| Legacy: G600 detect + каркас 0.1.0 | `gearport-legacy/*` | без замечаний |
| Litra/Keypad: `DeviceKind::Light`, `DeviceRole::Numpad`, фикстура 0.1.0 | `registry/litra.rs`, `registry/keypad.rs`, `mappings.rs`, `standalone.rs`, `cmd/devices.rs`, `fixtures/raw-hid/litra-keypad-0.1.0/` | без замечаний |
| Docs 0.1.0 + правки по ревью 0.1.0 | `docs/`, `packaging/winget/` | без замечаний |

## Что проверено точечно

1. **Guard `JOURNAL_VERSION`** (`guard.rs:37-85`): `JOURNAL_VERSION: u32 = 1`,
   `#[serde(default)]` на `version` - старые журналы без `version` читаются
   (`Unknown`/`1` -> политика совместимости, `JournalCheck` честно хранит
   источник); апдейт печатает `Журнал: v1` при `v1`; `write_journal` -
   единственный писатель, в `rollback` журнал только читается. Совпадает
   с `0.1.0-guard-journal-v.md`.

2. **`mic --json`** (`mic.rs:25-175`): `MicCommand::List { json }`, схема
   `{"schema_version": 1, "actions": {...}, "controllers": [...]}`, ключи
   совместимы с макросом `devices.rs`, `capabilities`/`mic`/`speaker` -
   флаги `Vec<String>` из пробы 0xD6, `serde_json::to_string_pretty`
   без паник. `MicCommand::status` не существует и не добавлялся -
   отчёт `0.1.0-mic-json.md` это фиксирует честно. Ожидаемо: `mic status`
   даёт `unrecognized subcommand` (поверхностно похоже на баг, но
   поведение задокументировано в отчёте волны).

3. **`receiver slots`** (`receiver.rs:147-302, 516-620`):
   `discover_receivers() -> (Vec<ReceiverReport>, Vec<ReceiverProblem>)`,
   `ProblemKind::{Bus, Unreadable}`, `问题::hint()` - константы, без
   паник; текстовый режим безусловно печатает проблемы в `stderr`,
   `No Logitech receiver found.` только при пустом `receivers` и пустом
   `problems`; `slots_json` добавляет `problems: [...]` и `hint`,
   прежние поля `schema_version`/`count`/`private_suppressed`/`receivers`
   не изменены. JSON-схема аддитивна - старые потребители не падают.
   Совпадает с `0.1.0-receiver-slots-hint.md`.

4. **Advice UI** (`advice.rs`): `#[non_exhaustive]` на публичной структуре
   результатов без паник; `set_focus_handle(S(s).into())` - валидный
   `FocusHandle` из `S`; `game_mode_probe_fresh` + `set_copy_state4`
   - корректный флаг сборки и `policy_toast`; фильтры `VisibleChip::{All,
   Yes, No}` - исчерпывающий `match`, новые фильтры добавлены до
   `VisibilityFilter` с `#[non_exhaustive]`. `search = None` даёт
   `Ok(Vec<(DeviceId, Vec<Advice>)>)`, `Some("")` -> пустой результат -
   поведение покрыто тестами `search_empty_reset`, `shown_is_also_the_filtered_ke`.

5. **Legacy G600** (`gearport-legacy/src/legacy/g600.rs`): `G600_DEVICE`
   (`0x046d:0xc24a`) в `G600_DRIVER_ID`, `遊戯::parse` на
   `[u8; 0x1E]`, `header+footer` проверяется с `matches_g600` и
   `G600_COLLECTION` (0x0080/0xff80) - расчёт сходится
   (`M total - 4 - 14 = 0x1E` при `profparte == 0x10`). `GamerMedia::detect`
   использует `G600_COLLECTION`, когда `usage_page`/`usage_id` совпадают
   с `G600_COLLECTION`, а не жёстко `1/2` - совпадает со стабом
   `g600_mouse_and_keyboard_collections_are_ignored`
   (`g600_node(0xff80, 0x0080)` -> `logitech-g600`; `1/2` и `1/6` ->
   `None`). Тесты 8+106 пройдены.

6. **Litra/Keypad 0.1.0**: `LITRA_DEVICES` (4 устройства + `LitraModel::Unknown`,
   `logitech_max = MaxName::try_new("Logitech").unwrap()`), `LITRA_GROUP =
   [VENDOR]; VENDOR = [0xff43]`; `KEYPADS`: `MetalKey = Keyboard` (1),
   `ThinkpadTrackPointKeyboard = Keyboard` (3), `Numpad = Keyboard` (2) -
   `DeviceRole` содержит `Numpad`, `DeviceId(17)` не содержит `Keyboard`;
   `mappings.rs`: `HidppDeviceType::{LightSensorDevice -> Light}`
   (`Keyboard` - нет), `ProgrammableController` -> `Unknown` намеренно -
   тест `an_illumination_light_is_the_light_kind` есть;
   `cmd/devices.rs`: строка `Litra ... | Light`. Фикстура
   `fixtures/raw-hid/litra-keypad-0.1.0/records.json` (schema 0.1.0) -
   3 устройства, `identity_unconfirmed: true`, `device_factory: true`,
   `completeness`, сходится со скаффолдом `category::detect`
   (`LitrasDescriptor`, `LITRA_GROUP = [0xff43]`). QA-тесты 35 пройдены.

7. **Docs/winget**: `EightPaws.Gearport.yaml` - `https://github.com/Anton-VK/
   gearport/releases/download/v0.1.0/…` (URL `latest` по редиректу),
   `installer`/`Silent`: `/quiet`, `SilentWithProgress`: `/quiet`,
   `AutoUpdateProgress: false`, хеши `0.1.0` - для выпускного 0.1.0
   ожидаемо: манифест 0.1.0-фейк, артефакты не пересобраны (показано
   плейсхолдером в `0.1.0-release.md`). `PROTOCOL_VERSION = 5` не
   менялся (в `gearport-ipc` нет диффов).

## Прогон тестов (проверка ревьюера, 29.12.2026)

- `cargo-msvc.cmd test -p gearport-cli -p gearport-legacy -p gearport-qa
  -p gearport-device-registry` - EXIT 0:
  `gearport-cli` 418, `gearport-legacy` 106 + 8 + 1 (ignored),
  `gearport-qa` 35, `gearport-device-registry` 35 - все `ok`.
- `cargo-msvc.cmd test -p gearport-desktop --bins` - EXIT 0,
  `1013 passed; 0 failed`.

(Базовый прогон волны 37: `0.1.0-guard-journal-v.md` - все гейты пройдены
на `9e168ad9`/`65da99cd`.)

## Замечания (не блокируют)

1. [Низкий] `0.1.0-release.md` фиксирует `mic --json` и `receiver slots`
   как «задачи 0.1.0» на хед `fa1ee02d`; к хеду `65da99cd` они уже
   реализованы (`0.1.0-mic-json.md`, `0.1.0-receiver-slots-hint.md`). Каждое
   утверждение в своём хеке, но два отчёта на разных хеках конфликтуют
   без оговорки - при обновлении 0.1.0 добавить ссылку на хеки.
2. [Низкий] `packaging/winget/EightPaws.Gearport.yaml`: `Silent` и
   `SilentWithProgress` одинаковые (`/quiet`), интерактивная установка
   не выделена; артефакты 0.1.0 не собраны (плейсхолдер в
   `0.1.0-release.md`) - ожидаемо до волны сборки.
3. [Низкий] Для 0.1.0 не заведён гейт версии в CI (`cargo test -p
   gearport-ipc` не проверяет `0.1.0`) - аналог замечания из
   `wave36-review.md#8`, остаётся нерешённым.

## Вердикт

`9e168ad9` (и последующий `65da99cd`) -- поправить в `docs/reports/
wave37-review.md` можно; правки к коду не нужны.

Контрольные цифры: 64 файла `fa1ee02d..65da99cd` (+2554/-188);
`cargo-msvc.cmd test -p gearport-desktop --bins` - `1013 passed`;
`cargo-msvc.cmd test -p gearport-cli -p gearport-legacy -p gearport-qa
-p gearport-device-registry` - `418 + 114 + 35 + 35 = 602` пройдено.