# 72 часа: UX-аудит настольного приложения (инженер desktop UI/UX, GPUI)

Репозиторий: `D:\work\gearport-wt\w5`, ветка `wave53/w5`.
Основание: `C:\Users\Greensneak\Documents\Gearport\plan-72h-0.1.x.md`, п. 1
(релиз 0.1.x) и п. 2 (тур 72 часа: мышь, G710+, ресиверы, импорт, обновления).
Дата: 2026-12-29.
Метод: чтение `crates/gearport-desktop/src`, `crates/gearport-ipc/src`,
`crates/gearport-agent-core/src`, `crates/gearport-device-registry/src`,
`crates/gearport-ui/locales/*.toml`, `docs/USAGE.md`, `docs/reports/bugs-summary.md`.
Код не менялся, сборка не запускалась, без push. Факты - по файлу и строке;
если нужен живой замер на ПК владельца, это помечено явно.

---

## 1. Информационная архитектура и навигация

### 1.1 Что видит владелец при первом запуске

- Окно открывается сразу: `windows/main_window.rs:34-66`, заголовок берётся
  из `main_titlebar_options(APP_NAME)` (`windows/main_window.rs:48`);
  `brand::APP_NAME` уже "Gearport"
  (`crates/gearport-ui/locales/en.toml:88`, `gearport = "Gearport"`).
- Пока пути к агенту нет, в строке заголовка показывается
  `common.loading` (`windows/main_window.rs:74-78`); для `AgentLinkState::Connecting`
  и `AgentLinkState::Unreachable` подпись меняется на
  `app.agent_connecting` / `app.agent_unreachable`
  (`windows/main_window.rs:84-92`), рядом - `common.retry`.
- Тело: `app/home.rs:734-745` - тихая загрузка (`app.scanning_for_devices`),
  затем `app.no_devices_connected` ("Устройства не найдены"),
  `app.no_devices_connected_help` ("Вставьте приёмник в USB-порт...") и
  `app.quit_logi_options_hid_access`
  (`en.toml:198`: "Quit Logi Options+ first because both apps require
  exclusive HID++ access"). Пустое состояние честное: объясняет причину
  конфликта и просит закрыть Logi Options+.
- Служащее восстановление: `app/settings_reset` ("Сбросить настройки...")
  в `app/status.rs`.

Пробел: на пустом экране нет кнопок "Добавить устройство", "Импорт",
"Настройки" - эти пути только в меню `windows/app/menu.rs` и в трее.
Новичок их не найдёт, не зная меню: пустое состояние молчит.

### 1.2 Где живут функции

Функция            | Где сейчас
------------------- | ----------------------------------------------------------
Устройства         | карточки в теле, `app/home.rs:734-800`
Детали устройства  | `app/detail.rs` + `app.rs:55-91`: вкладки по `capabilities`
                   | (Buttons, ActionsRing, Keys, Pointer, Lighting,
                   | Camera, Light, Audio, Device)
Мышь               | вкладки внутри карточки
Клавиатура G710+   | карточки нет (раздел 3)
Ресиверы           | `windows/settings/receivers.rs` - внутри "Настройки"
Импорт             | `windows/import_wizard.rs`, из меню "Импорт"
Обновления         | `windows/settings/updates.rs`,
                   | `windows/update_consent.rs`, `services/updater`
Диагностика        | `windows/settings/diagnostics.rs`
Настройки          | `windows/settings.rs:487-518`: General, Updates,
                   | (Diagnostics - только macOS), Appearance, Assets,
                   | (Permissions - только macOS/Linux), Receivers, About

### 1.3 Что перегружено, спрятано, непонятно

- Ресиверы и импорт спрятаны в "Настройках", хотя нужны в момент
  анонса или подключения устройства.
- Вкладки карточки устройства зависят от `capabilities`: у мышки без
  подсветки вкладка `Lighting` просто не появится, и владелец не
  узнает, почему.
- Диагностика недоступна на Windows
  (`windows/settings.rs:515-517`), хотя задача "замер отзывчивости"
  упирается в диагностику.
- В импорте счётчики "Готово" не показывают, что было до и после:
  нет сводки "перенесено N из M, пропущено K".
- Итого: навигация корректная для инженера, но не для владельца.

---

## 2. Живой импорт G HUB / LGS в GUI

### 2.1 Что есть

`windows/import_wizard.rs` (1573 строки) - мастер из 4 карточек:

1. "Источник": G HUB или LGS + "Обнаружить"
   (`:642-671`, `:830-860`); работает через `MigrateRequest::Detect`
   (`crates/gearport-ipc/src/ipc.rs:1301-1305`).
2. "План": строки маппингов, чекбоксы и `import_wizard.plan_edit_hint`
   (`:1410-1453`).
3. "Песочница": путь и "Применить" (`:693-695`, `:1007-1011`),
   `MigrateRequest::Apply` (`:1053-1070`).
4. "Готово": счётчики `written` / `skipped` / `failed`
   (`:1222-1247`), "Копировать JSON" (`:578-594`),
   "Откатить" (`:1147-1174`, `MigrateRequest::Rollback`).

Ошибки: `windows/import_wizard.rs:1517-1550` - при `status != "ok"`
печатается `common.unknown_error` плюс исходный текст агента; текст
копируется в буфер. Честно, но не по-человечески.

Контракт: `MigrateRequest` (`crates/gearport-ipc/src/ipc.rs:1301-1323`) -
`Detect`, `Apply`, `Verify`, `Rollback`, `Status`; документация прямо
говорит, что операции песочные и не пишут вне песочницы. Текст импорта
уже переведён: `import_wizard.*` в `crates/gearport-ui/locales/en.toml`
и `ru.toml`.

### 2.2 Чего нет (главное)

- **Живого применения нет.** `Apply` работает только в песочнице;
  "перенести в рабочий конфиг" в GUI не существует - только
  `gearport migrate ...` в `docs/USAGE.md`. Для владельца, у которого
  G HUB/LGS уже удалён, импорт в GUI ничего не возвращает в ногу.
- **Нет подтверждения перед "Применить"**: `:693-695` сразу шлёт
  `MigrateRequest::Apply`, без диалога "что будет записано".
- **Нет прогресса**: только спиннер `is_running` (`:759-778`), без
  шагов и процентов - для импорта на сотни строк это мучение.
- **Откат спрятан**: существует (`ipc.rs:1301-1305`), но живёт в
  карточке "Готово" (`:1147-1174`), а не в основном сценарии.
- **Нет бэкапа**: песочная запись не оставляет пути отката.
- **Ошибки - не человекочитаемые**: сырой текст агента
  (`:1517-1550`).

Вывод: мастер - "песочный предпросмотр", а не замена Logitech. Для
72 часов нужен живой путь: бэкап -> confirmation -> прогресс ->
применение -> откат.

---

## 3. Панель G710+

### 3.1 Что есть

- В реестре `crates/gearport-device-registry/src/` G710+
  (`046d:c24d`) не описан - ни в `category.rs`, ни в `standalone`
  (проверено grep: пусто).
- Бэкенд есть: `crates/gearport-agent-core/src/g710.rs` -
  `run_g710` (`:16-37`) с `Status`, `Leds`, `Backlight`, `GameMode`,
  `Profile`, `Remap`, `Backup`; ошибки - в `g710_err.rs`
  (`GAMING_HARDWARE_PRESENT`, `UNVERIFIED_WRITE_*`).
- В GUI G710+ не виден: `grep -rn "g710" crates/gearport-desktop/src`
  даёт только `features/advice.rs:25,329-363` (справочник советов) и
  `app/home/unified.rs:243-256` (исключение закрытых профилей).
  Модуля `windows/details/g710/` нет.
- На уровне IPC: `crates/gearport-ipc/src/ipc.rs:1302-1309`
  (`crate::G710Request`) существует, но `gearport-desktop` его
  ни разу не вызывает (проверено grep: в `crates/gearport-desktop/src`
  нет `run_g710`/`G710Request`).

### 3.2 Что требуется по п. 2 блока B

"Живой" импорт G710+ (подсветка, game mode, LED M, G1-G6) через
`crates/gearport-agent-core/src/g710.rs`. UX-минимум:

- карточка "LogiTech G710" с зонами "Состояние" (`Status`,
  `backup`, LED M), "Подсветка", "Игровые режимы", "Профили";
- "Сохранить" с цепочкой `Backup` -> правка -> запись ->
  `Verify` (если есть) и понятной ошибкой при
  `UNVERIFIED_WRITE_*`;
- раскладка G1-G6 как отдельная вкладка;
- тексты `g710_no_backup`, `g710_saved_ok`, `g710_restore_failed`.

### 3.3 Требует живого замера

- Есть ли реальный откат: в `run_g710` я не видел `Restore` -
  только `Backup`/`Status`; надо проверить.
- Что делает `UNVERIFIED_WRITE_*` с подсветкой на живом
  устройстве.

---

## 4. Ресиверы: сопряжение, отвязка, слоты

### 4.1 Что есть

`windows/settings/receivers.rs`:

- `"receivers.no_receiver"` (`:26-29`) - пустое состояние с
  описанием;
- `"receivers.slots_used"` / `"receivers.slots_occupied"` (`:41-56`) -
  заголовок группы "N из M";
- карточки слотов: `"device.receiver_slot_number"` (`:72-79`),
  `"receivers.empty_slot"` (`:104`), `"device.connected"` /
  `"device.offline"` (`:112-114`);
- старая пара: `"receivers.old_pairing_of"` (`:123`) и
  `"receivers.unpair"` (`:127`), id кнопки
  `"receiver-{i}-unpair-{slot}"` (`:126`).

`windows/unpair_failed.rs:12-68` - модалка ошибки отписки.
`windows/add_device.rs` и `windows/flow/pairing.rs` - сопряжение
через "Добавить устройство".

### 4.2 Чего нет

- Нет кнопки "Подключить G710+" или "Добавить" в пустом состоянии
  (`:26-29`) - только текст.
- Слоты не показывают "занят/свободен" явно: `"receivers.slots_occupied"`
  считается по непустым слотам, но владельца это не успокаивает.
- `unpair` есть, но нет "снять все старые пары" одним действием.
- `pair`-путь для G710+ через `run_pair` в
  `crates/gearport-agent-core/src/` не привязан к `c24d` (требует
  проверки).

### 4.3 Требует замера

- Поведение `Backup` без `Restore` в `g710.rs`: если `Backup`
  не оставляет восстановления - это мина для владельца.

---

## 5. Отзывчивость, i18n, локали

### 5.1 Отзывчивость

- Цикл `select!` в `crates/gearport-desktop/src/runtime.rs:140-230`:
  `updates.recv()`, `commands`, `sync_doneRX`, таймеры `camera_scan`
  (`:66-70`), `ast_*` (`:265-341`); фон - `spawn`, блокирующих
  вызовов в UI-потоке не видно.
- Окно `windows/main_window.rs:59` использует `is_loading` со
  `spawn_pending_window`, `window_size` (257x361) - это "готово к
  показу", не "замер".
- Бюджеты 72 часов (п. 2 плана): холодный старт <= 3 c, отклик
  <= 100 мс, кадр <= 200 мс, RAM <= 150 МБ, CPU <= 1%. Измерить
  на ПК владельца: `cargo run -p gearport-desktop` (+
  `--log-level debug`, Windows-профилирование `wpr.exe`).
  Точки: `windows/main_window.rs:59` (`is_loading`),
  `app/home.rs:734` (`scanning_for_devices`), `runtime.rs:140`.

### 5.2 i18n и локали

- Механизм: `rust_i18n::i18n!` в `main.rs`, fallback `"en"`,
  каталоги в `crates/gearport-ui/locales/*.toml`, `en.toml` - источник
  истины; ключи теряются как "ключ", если каталог отстаёт
  (`services/i18n.rs:1-24`).
- Выбор языка: `gearport_core::locale::activate` +
  `AppState::commit_language` (`services/i18n.rs:26-39`); в тестах
  - `rust_i18n::set_locale` (`app/detail/backlight.rs:366,409,421,444`).
- Каталог: 24 файла в `crates/gearport-ui/locales/`:
  `be, cs, da, de, el, en, es, fi, fr, it, ja, ko, nb, nl, pl,
  pt-BR, pt-PT, ru, sv, tr, uk, zh-CN, zh-HK, zh-TW`.
- Для владельца (ru): ключи `import_wizard.*`, `settings.*`,
  `common.*` в `ru.toml` покрыты; паритет ключей отслеживают тесты
  `gearport-ui`.
- Конкретные точки: `en.toml:198` и `:598` - упоминание
  `Logi Options+` в тексте конфликта (это корректно, но должно
  быть видимым в пустом состоянии); `windows/main_window.rs:48` -
  `APP_NAME` уже "Gearport", остатков "Logitech G HUB" в UI не
  найдено (проверено grep).

---

## 6. Задачи 72 часов: файлы, часы, порядок, критерии

### Блок A. Информационная архитектура (10 ч)

1. Пустое состояние с кнопками "Добавить устройство", "Импорт",
   "Настройки" - `app/home.rs:734-800` - 3 ч, P0.
2. Быстрый доступ к "Ресиверы" из карточки устройства -
   `windows/settings/receivers.rs`, `app/home.rs` - 2 ч.
3. Подпись вкладки "нет в этой модели" для `capabilities` -
   `app.rs:55-91` - 3 ч.
4. Диагностика для Windows в `windows/settings/diagnostics.rs` -
   2 ч (иначе на ПК владельца диагностики нет).

### Блок B. Живой G710+ (16 ч)

5. Реестр `c24d` + `probe_and_identity` -
   `crates/gearport-device-registry/src/` - 3 ч.
6. `run_g710` + обвязка `Backup`/`Restore`/`Verify` + понятные
   ошибки - `crates/gearport-agent-core/src/g710.rs`,
   `crates/gearport-agent/src/` - 4 ч.
7. Панель "Состояние/Подсветка/Режимы/Профили" -
   `windows/details/g710/` (новый модуль) - 5 ч.
8. Кнопки "Бэкап"/"Откат" с обработкой `GAMING_HARDWARE_PRESENT` -
   2 ч.
9. Тексты `ru`/`en` - `crates/gearport-ui/locales/` - 2 ч.

### Блок C. Живой импорт G HUB / LGS (20 ч)

10. Живой путь в `MigrateRequest`: бэкап, верификация, откат -
    `crates/gearport-ipc/src/ipc.rs:1301-1323` (правило
    `gearport-ipc/AGENTS.md`: формат только append-only) - 6 ч.
11. Мастер: бэкап -> подтверждение -> прогресс -> готово -
    `windows/import_wizard.rs:642-671, 693-695, 1053-1070` - 6 ч.
12. Человекочитаемые ошибки - `:1517-1550` - 4 ч.
13. Откат в основном пути - `:1147-1174` - 2 ч.
14. Тесты `status_ok`/`verify` - 2 ч.

### Блок D. Ресиверы (8 ч)

15. "Подключить G710+" в пустом состоянии -
    `windows/settings/receivers.rs:26-29` - 2 ч.
16. Явно "слоты заняты/свободны" - `:43-78` - 2 ч.
17. Отписка слотов с сохранением/откатом - `:87-127` - 2 ч.
18. "проверить сопряжение" -
    `windows/flow/pairing.rs` - 2 ч.

### Блок E. Отзывчивость и замер (8 ч)

19. Наблюдение карточек (`windows/main_window.rs:59`) - 2 ч.
20. Замер `is_loading`: старт <= 3 c - `windows/main_window.rs:59` -
    1 ч.
21. Трассировка `runtime.rs:140` - 230, `O(N)` перерисовка - 2 ч.
22. Профиль CPU/RAM/кадров на ПК владельца (`wpr.exe`,
    `--log-level debug`) - 3 ч.

Итого 62 ч + 10 ч буфер = 72 ч.

### Критерии UX-приёмки (проверка без разработчика)

- Первый запуск: карточки или пустое состояние с тремя кнопками
  ("Добавить", "Импорт", "Настройки").
- Импорт: бэкап -> подтверждение "Что будет записано" -> прогресс
  ("Шаг 3/6") -> "Готово, перенесено N из M, ошибок 0", и "Откат"
  доступен в любом месте.
- G710+: подсветка +/-, "Сохранить" -> бэкап -> запись ->
  "Готово, проверено"; "Откат" работает даже после перезапуска.
- Ресиверы: "Свободно 2 из 4", "Подключено: G502 X", "Слот занят".
- Отзывчивость: старт <= 3 c; карточка/клик/скролл без видимых
  подтормаживаний; CPU <= 1%, RAM <= 150 МБ, кадр <= 200 мс на
  замере владельца.

---

## 7. Итог

- Главная дыра: им G HUB/LGS песочный и без живого применения;
  G710+ не виден в GUI вообще.
- Быстрый выигрыш (28 ч): A1 + B5 + B6 + C10 + C11 - владелец
  получает рабочую замену Logitech.
- Остальное (C12-C14, D15-D18, E19-E22) - доводка до 72 часов и
  приёмка на ПК владельца.