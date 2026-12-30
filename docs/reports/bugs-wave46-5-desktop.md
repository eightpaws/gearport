# Волна 47 (w7): поиск ошибок — gearport-desktop (глубокий разбор)

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w7`, ветка `wave47/w7`,
HEAD `3c8fd49d`. Код не менялся; отчёт только.

Инструментарий (Windows/MSVC): `D:\work\gearport\cargo-msvc.cmd`.

## Метод

Полное чтение зоны: `state.rs`, `state/*` (37 модулей, включая `light.rs`,
`devices.rs`, `flow.rs`, `bindings.rs`, `inventory.rs`, `config.rs`,
`events.rs`, `device_store.rs`, `agent.rs`, `settings.rs`, `load.rs`),
`features/macros.rs`, `features/named_profiles.rs`, `features/inspector.rs`,
`features/advice.rs`, `features/battery_health.rs`, `app.rs`, `app/detail/*`,
`windows/import_wizard.rs`. Две трети объёма прочитаны параллельными
субагентами, спорные находки перепроверены чтением исходника.

Проверки, результаты которых не вошли в отчёт как баги:

- Все `unwrap()/expect()/panic!()` в нетестовом коде зоны — отсутствуют
  (сканирование по `#[cfg(test)]`-границам); в тестах — легитимны.
- `tr!()`-ключи всех файлов зоны (268 штук) присутствуют во всех 24
  каталогах `gearport-ui/locales`, плейсхолдеры совпадают (скриптом).
- `MigrateRequest::Apply` не несёт правки плана — мастер честно перестраивает
  план в агенте, `EditPlan` — только UI-модель; гонок в `import_wizard.rs`
  нет: `busy`-флаг сериализует шаги, `retarget`-индекс живёт до `finish`.
- Генерационный фенс `LightWrite` по `request_id` (`light.rs:213-261`)
  корректен; `wrapping_add` счётчиков безопасен; `collapse_duplicate_pairings`
  (`devices.rs:454-514`) индексы валидирует до `retain`.

Тесты на HEAD: `cargo-msvc.cmd test -p gearport-desktop` —
**1024 passed, 0 failed**.

## Находки

### 1. [High] Воскрешение устаревшего `manual_override` после камера-перехода — `state/light.rs:650-669`, `485-523`, `323-332`

`light_mode_override_rollback` захватывает `manual_override` в момент старта
записи, а `set_camera_active` при реальном переходе камеры обнуляет
`manual_override` у всех сессий. Если запись в этот момент ещё в полёте и
потом падает, `finish_light_write`/`restore_manual_override`
(`light.rs:487-491`, `517-521`, `863-875`) записывает обратно **докамерное**
значение. Воспроизведение (macOS, `auto_camera=true`): пользователь гасит
свет вручную (запись в полёте, `light.rs:782,790`) → камера выключается,
`set_camera_active(false)` очищает все `manual_override` → запись на свет
падает (таймаут/занято) → `restore_manual_override` возвращает `Some(prev)`.
Итог: `light_enabled_for` (`light.rs:307-318`) показывает состояние по мёртвому
override вместо `camera_active`, переключатель требует двойного нажатия. Тот
же дефект через наследование rollout из superseded-записи
(`light.rs:655-659`).

### 2. [Medium] Сброс выбора на индекс 0 после переключения ключа при route-adoption — `state/inventory.rs:138-142`

`previous_key` берётся `inventory_key()` **старой** записи (для HID — старый
`config_key`, например `receiver:<uid>:slot:<n>`). Если `adopt_routes`
переключил запись на канонический `unit:…`-ключ, перестроенный `merged_list`
(строки 90-94) уже содержит **новый** `config_key` того же устройства →
`position(...)` не находит → `unwrap_or(0)` → выбор прыгает на первую карту
галереи на один цикл снапшота. Воспроизведение: конфиг до schema-5, выбрана
прижившая запись `receiver:`-ключа, первый после запуска рефреш с
адаптацией → потеря выбора (`select_device` не вызывается,
`config.selected_device` не обновляется).

### 3. [Low] Проекция биндингов меняется до проверки `persistent_config_key` — `state/bindings.rs:384-398` (и `431-443`)

`commit_binding` вставляет `action` в `self.bindings.button_bindings`
(строка 386) **до** выхода `let Some(key) = … else { … "kept in memory
only" }` (строки 388-398); `clear_binding` аналогично (строка 436). Для
непостоянного устройства (недо-probes) правка живёт только в проекции: UI
показывает её, `config`/агент — нет; следующее `refresh_binding_projections`
молча откатывает. Для постоянного пути дефекта нет —
`restore_config_projections` перестраивает проекцию.

### 4. [Low] Онлайн-устройство без `light_capabilities` получает «успешное» сохранение без записи на устройство — `state/light.rs:706-745`

Если `record.light_capabilities == None` (не задирено с момента старта
агента), `commands` пуст → `NonZeroUsize::new(0) == None` → весь блок записи
(включая `light_found_offline`) пропускается, и выполнение падает в прямое
сохранение `config.set_light` (строки 739-745). Устройство **онлайн**
(`route == Some`), но команда на свет не уходит: UI показывает новое
состояние, конфиг расходится с железом без какой-либо индикации
(`Offline`/`Failed` не выставляются).

### 5. [Low] Отклонённая правка `[flow]` молча равна успешному no-op — `state/flow.rs:502-526`

`commit_flow` создаёт `events` **до** попытки правки (строка 507) и при
`FlowConfigError` возвращает **те же** `FlowChanged`-события, что и при
«ничего не изменилось» (строки 508-513); ошибка уходит только в `warn!`.
Пользователь не получает ни ошибки, ни отличия от игнора.

### 6. [Low] Устаревший `active_tab` блокирует реперент после исчезновения вкладки — `app.rs:810-821` + `app.rs:434-448`

`render_content` выводит `active` (текущая вкладка с фолбэком, если
сохранённый `self.active_tab` исчез из набора вкладок после изменения
capabilities), но **не записывает** фолбэк обратно в `self.active_tab`.
`repaints_for` гейтит реперент по `self.active_tab`. Воспроизведение:
открыть устройство, активная вкладка исчезает из `tabs_for` после
обновления capabilities → экран показывает фолбэк-вкладку, но
`self.active_tab` устаревший; последующий `DpiChanged`/`BacklightChanged`
не вызовет реперент уже показанного контента, пока другое событие не
перерисует окно.

### 7. [Low] Диалог переименования хоста закрывается при молчаливом отказе — `app/detail/easy_switch.rs:287-303`

`on_ok` возвращает `true` (диалог закрывается), даже когда
`rename_easy_switch_host` отклонил переименование (устаревшее чтение,
офлайн, `state/easy_switch.rs:81-121` — все ветки молча возвращают
`StateEvents` без ошибки). На практике модалка блокирует смену устройства,
а стейт отклоняет запись молча; уровень UX, не повреждение данных.

### 8. [Low] Английские захардкоженные строки уровня батареи — `features/inspector.rs:354-373`

`battery_label` выводит `Critical`/`Low`/`Good`/`Full`/`Unknown` сырыми
строками вместо `tr!()`-ключей (в отличие от соседних `inspector.*`
ключей, у которых переводы есть во всех 24 локалях). В русскоязычном UI
строка баланса смешанная: «64% · Батарея» при уровне «Low».

### 9. [Low] Результат `persist_and_reload` игнорируется в большинстве `commit_*` — `state/named_profiles.rs:79,133,153,177,195`, `state/bindings.rs:351-817`

При провале записи `config.restore()` откатывает live-конфиг и выставляет
`ConfigIssue::Persistence`, но эти коммиты всё равно возвращают `Ok(events)`
и не докудают `SettingsChanged`. Fail-closed-уведомление всего окна
появится только при следующем постороннем событии, которое вызовет
реперент — до этого UI может показывать расшедшееся состояние.
`(state/flow.rs:519)` — единственный пример, где результат проверен.

### 10. [Info] Библиотека макросов — только in-memory, replay никуда не уходит — `state/macros.rs:77-181`, `features/macros.rs:1-7`

`MacroState` живёт в `AppState`; `request_replay` лишь считает запросу
(«until an IPC contract for replay exists»), перезапуск приложения
стирает библиотеку. Задокументировано как заглушка, но пользовательская
функция «создать макрос» фактически не переживает сессию и не воспроизводит
клавиши — стоит пометить в UI или истекать явно.

## Итог

1 High (гонка `manual_override` в `life-cycle` записи света), 1 Medium
(сброс выбора после `adopt_routes`), 6 Low, 1 Info. Сам фенс `LightWrite`
и генерационные проверки в `app.*` исправны; главные рисковые зоны —
живопись `manual_override` при камера-переходе и молчаливый
`persist_and_reload`-фейл без `SettingsChanged`.

Файлы не изменялись.