# UI-инспектор: ревью коммита f203ea97 — 28.12.2026

Ревью артефакта `f203ea97` (`wave25: ui-inspector`, `crates/openlogi-desktop`
+ `crates/openlogi-ui/locales`). Код не менялся; ниже — итог проверки по
пяти осям и список наблюдений.

## Вердикт

Коммит в целом качественный: IO-граница соблюдена (прямого HID нет),
 состояние читается из снапшота агента, паник-точек нет, i18n паритетен
 по всем 24 каталогам. Есть несколько замечаний (ниже), ни одно не
 блокирует.

## 1. Чтение/запись состояния

- Все данные — из `AppState::try_read`/`from_state`: `current_record()`,
  `receivers()`, `camera_audio`, флаг `show_inspector` чисто
  презентационный (`set_show_inspector` не пишет ни в конфиг, ни в
  снапшот) — соответствует контракту `openlogi-desktop`.
- `set_camera_audio` возвращает `StateEvent::CameraChanged` только при
  реальном изменении (сравнение `==`), т.е. лишний repaint не
  генерируется — хорошо.
- Замечание: при `set_camera_audio` возвращается
  `CameraChanged`, а не отдельный `InspectorChanged`; допустимо
  (репатринг), но при точечном сигнале в будущем нужен свой вариант.

## 2. IO-граница (нет прямого HID)

- Проверено `git grep openlogi-hid` по `crates/openlogi-desktop`:
  совпадений нет. Инспектор импортирует только `openlogi-core`
  (`DeviceRoute`, `LOGITECH_VENDOR_ID`, `ReceiverBrand`) и
  `openlogi-camera` (host-инвентарь микрофонов/гарнитур) — это не
  HID++-канал.
- `CameraAudio::scan()` вызывается только из `runtime.rs` внутри
  `background_executor` (строки 160, 217), никогда в render-пути —
  корректно, UI-поток не блокируется.
- Инспектор не делает ни одной записи; `kind` рендерится через
  `tr!(kind.translation_key())`, что переиспользует существующий
  каталог.

## 3. i18n

- Секция `[inspector]`: 31 ключ (не 30, как указано в
  `docs/reports/0.1-ui-inspector.md` — мелкое расхождение в отчёте
  оригинального PR) во всех 24 каталогах, порядок и плейсхолдеры
  (`%{name}`) совпадают: проверено парсингом паритета.
- `title_for = "Inspector: %{name}"` — плейсхолдер есть во всех
  каталогах, инспектор его подставляет.
- `LOCALE_LOCK` в гпуй-тесте — штатный приём репозитория.

## 4. Паники

- В `inspector.rs` нет `.unwrap()`, `.expect(`, `panic!`, `unreachable!`,
  `assert!` вне тестовой модели (проверено git grep).
- `receiver_slots` — `find()` без `expect`; пустой результат даёт
  `slots.is_empty()`, рендер это обрабатывает.
- `mask_serial` для `<4` символов показывает `…{visible}` без паники;
  для `1234` — `1234` (тест есть).
- `vid_pid::from_str_radix(...).ok()` — без паники.
- `tr!` — макрос рендера, паник-безопасен (ключи паритетны).

## 5. Тесты

- Юнит: 5 тестов в `inspector.rs` — покрывают «нет устройства»,
  маскирование, `capability_names`, проекцию `046d:b023`, Bolt-слоты
  (6 слотов, 1 занят).
- GPUI: `the_inspector_sidebar_toggles_from_the_header` в `app/tests.rs`
  — переключение скрыт→виден→скрыт через `debug_bounds`, проверка
  вхождения в окно.
- Паритет каталогов: `catalog_parity` — `ok` (1 passed) прогнан
  `cargo-msvc.cmd`.
- `cargo-msvc.cmd test -p openlogi-desktop --bins features::inspector` —
  `5 passed; 0 failed; ... 947 filtered out` (этот прогон) — все
  юнит-тесты инспектора зелёные.

## Замечания и рекомендации

1. `docs/reports/0.1-ui-inspector.md` говорит «30 ключей», фактически
   в `[inspector]` 31 (включая `title_for`). Мелкое расхождение, не
   влияет на код.
2. `capability_names` возвращает `Vec<&'static str>` с сырыми именами
   фич (`buttons`, `pointer`, ...). Это осознанный выбор («стабильные
   имена»), но в UI они не локализованы и не прогоняются через
   `tr!`. Если в будущем захотятся локаль-зависимые подписи, нужен
   каталог `capability.*`.
3. `vid_pid` для `DeviceRoute::Direct/RawHid` берёт `vendor_id` из
   маршрута и форматирует `{vendor_id:04x}:{product_id:04x}`; для
   `Bolt/Unifying` — `record.wpid`, для `Camera` — `model_key` как
   16-ричный u16. Логика разная по ветвям; пока корректно, но стоит
   держать в уме при расширении.
4. `set_camera_audio` в `AppState` дублирует сравнение `==` и возврат
   `StateEvents`; это локально правильно, но если появится второй
  «хостовый» инвентарь, лучше вынести в общий паттерн.
5. В тесте `the_selected_device_projects_identity_from_the_snapshot`
  ассерт `data.vid_pid.as_deref() == Some("046d:b023")` — жёсткое
  значение из фикстуры; при смене фикстуры тест сломается. Это норма
  для регрессионного теста, но знает.

## Верификация

- `MSYS2_ARG_CONV_EXCL='*' MSYS_NO_PATHCONV=1 cmd /c
  'D:\work\gearport\cargo-msvc.cmd test -p openlogi-ui --test
  catalog_parity'` — 1 passed.
- `MSYS2_ARG_CONV_EXCL='*' MSYS_NO_PATHCONV=1 cmd /c
  'D:\work\gearport\cargo-msvc.cmd test -p openlogi-desktop --bins
  features::inspector'` — `5 passed; 0 failed`.
- Статический анализ: `git grep` по `unwrap/expect/panic/openlogi-hid`
  в `crates/openlogi-desktop/src/features/inspector.rs` и по
  `openlogi-hid` в `crates/openlogi-desktop` — пусто.
- Паритет 24 каталогов по ключам/порядку/плейсхолдерам `[inspector]` —
  скриптом, все `set_ok: True`, `order_ok: True`, `_ph_ok: True`.