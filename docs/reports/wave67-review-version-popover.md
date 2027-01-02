# wave67 review w16: version popover UX и паттерны GPUI

Проверка на head cd80f5de в worktree D:/work/gearport-wt/w16 (ветка wave67/w16).
Задача:read-only ревью для потока w1 (попап обновлений на клик по версии) -
какие компоненты попапов/меню уже есть, где грабли, и конкретный рецепт
реализации. Файлы не менялись, кроме этого отчёта.

## Что уже есть в кодовой базе

### Текущий штамп версии

- `crates/gearport-desktop/src/ui/version.rs` - `version_stamp(cx)` это
  `div().absolute().bottom(px(6)).right(px(10))`, чистый текст, без хит-зоны;
  doc-комментарий прямо обещает "blocks no clicks". Кликабельность нарушает
  этот задокументированный контракт - комментарий надо переписать вместе с
  кодом, а не оставить врать.
- Штамп ставится в двух местах: `app.rs:722` (рамка главного окна, поверх
  контента) и `windows/settings.rs:563` (рамка настроек). Попап должен
  работать в обоих; единственный общий узел - сама функция `version_stamp`.
- Тест `the_shell_stamps_the_version_inside_window` (version.rs:67) ищет
  `debug_bounds("version-stamp")` - селектор сохранить.

### Готовый компонент попапа (есть, не изобретать)

- `gpui_kit::component::popover::{Popover, PopoverState}` (gpui-kit v0.8.1,
  crates/component/src/popover.rs, оборачивает `gpui_base::Popover`).
  Живой пример в репозитории: `features/profiles/picker.rs:40` -
  `add_app_popover`: `.anchor(...)`, `.appearance(false)`, `.trigger(...)`,
  `.on_open_change(...)`, `.content(move |state, window, cx| ...)`, закрытие
  через `WeakEntity<PopoverState>` + `state.dismiss(window, cx)`.
- Семантика якорей (popover.rs:421-428, таблица `arrow_anchor`):
  `Anchor::Top*` размещает контент НИЖЕ триггера (`Placement::Bottom`),
  `Anchor::Bottom*` - ВЫШЕ (`Placement::Top`). Для штампа в нижнем правом
  углу нужен якорь, открывающий панель вверх; точную пару
  `Anchor`/`Placement` зафиксировать тестом через `debug_bounds`, а не
  угадыванием - в тестах пиппера контент появляется только после второго
  кадра отрисовки (см. грабли).
- Альтернатива для правого клика - `menu::ContextMenuExt` (используется в
  `app/home/views.rs:18`), но для планшета по левому клику подходит именно
  `Popover`.

### Состояние и updater

- `AppState::commit_update_channel(channel)` уже существует
  (`state/settings.rs:75`), пишется в конфиг и персистится.
- `commit_auto_update(bool)` в этом worktree НЕТ (это w2). Единственное
  related-поле сейчас - легаси `auto_install_updates`, которое игнорируется
  при загрузке (`gearport-core/src/config/settings.rs:189`). w1 обязан
  сослаться на метод w2 и пометить compile-зависимость, как предписывает
  tasks.md.
- Общий updater берётся через `platform::updater::shared(cx) ->
  Option<Entity<Updater>>` (updater.rs:274). Готовый образец запуска -
  `app/menu.rs:167` `check_for_updates`: если shared-updater есть, зовём
  `Updater::check`; иначе (движковый путь) открываем Settings -> Updates.
  Кнопке "Update now" не нужен собственный `Entity<Updater>` - это плодил бы
  второй независимый апдейтер.
- Канал привязан к запуску: `ChannelInUse` - глобал, решённый в `install`;
  смена в настройках применяется со следующего запуска (шапка updater.rs:36-39).
  Немедленное применение - работа w8 (`switch_channel`). w1 лишь коммитит
  канал и перезапускает проверку; не пытаться «починить» применяемость
  канала внутри попапа.
- Статусы и готовые паттерны уже описаны в `windows/settings/updates.rs`
  (`hero_action`, `channel_segment` с `ButtonGroup`): тот же паттерн
  сегментного переключателя Stable/Beta переиспользуем визуально, но с
  собственными id.

### Локали

- `updates.channel_stable` / `updates.channel_beta` уже в каталогах
  (en.toml:649-650) - используем как есть.
- Новых ключей контракта (`updates.auto_update`, `update_now`,
  `latest_changes`, `no_notes`) в каталогах ещё нет - их добавляет w10.
  w1 не редактирует locale-файлы; сборка w1 зависит от слияния w10 (или от
  порядка мерджа веток волны). `tr!` разворачивается через
  `rust_i18n::t!` с `fallback = "en"` (main.rs:44): до появления ключей
  рендер вернёт сырой ключ - косметика, не паника, но тесты содержимого
  попапа надо гонять после мерджа w10.
- В тестах с i18n держать мьютекс `LOCALE_LOCK` и выставлять локаль
  (образец: `windows/settings/updates.rs:479`).

### CHANGELOG

- Корневой `CHANGELOG.md`, CRLF, первая секция сейчас русская
  («## Gearport 0.1.2 - доработки...»). `include_str!("../../../../CHANGELOG.md")`
  из `ui/update_popover.rs` достижим; парсер - чистая функция над `&str`,
  её тестируем без GPUI.

## Грабли (проверенные по коду)

1. Отложенная отрисовка попапа. `BasePopup` захватывает якорь триггера
   отложенно: в тестах после `simulate_click` нужны ДВА прохода
   `window.draw(cx).clear(cx)`, прежде чем `debug_bounds` контента что-то
   найдёт (picker.rs:411-415, с комментарием об этом). Одного кадра мало.
2. Коллизия debug-селекторов. В настройках уже заняты id
   `update-channel-stable` / `update-channel-beta` (updates.rs:246-247) и
   кнопки `update-install` / `update-check`. Селекторы w1
   (`update-channel-stable/beta` по tasks.md) пересекаются с ними. В разных
   окнах это не сломает рендер, но сломает или замутнит тесты, которые
   ищут bounds по имени. Рекомендация: префиксовать селекторы попапа
   (`version-popover-channel-stable` и т.п.) либо жёстко ограничить поиск
   окном попапа; зафиксировать выбор в тестах.
3. Хит-зона против «не перехватывает клики». Делая штамп кнопкой, проверяем,
   что в нижнем правом углу нет интерактива, который теперь накрыт (карусель
   центральный, риска мало, но проверить глазами на моковом агенте стоит).
   Сам контент попапа уже идёт с `.occlude()` (popover.rs) - клики сквозь
   планшет не протекут.
4. `Root` рисует шиты и диалоги поверх представления приложения (комментарий
   app.rs:712-714); окно-контролы клиентского тайтлбара - последний ребёнок.
   Попап живёт внутри обычного рендера и под шиты не попадёт; не выносить
   его в отдельное окно.
5. Не создавать второй `Entity<Updater>` и не читать канал в обход
   `channel_in_use` - источник истины один (правило single source of truth
   из AGENTS.md).
6. Обновление галереи: если попап оформляется как переиспользуемый
   компонент, правило крейта требует записи в `ui/gallery.rs` тем же
   коммитом; `gallery.rs` не входит в разрешённые файлы w1 - либо держать
   попап модулем `update_popover.rs` (не галерейным), либо согласовать
   расширение списка файлов.

## Рецепт реализации для w1

1. `ui/version.rs`: превратить штамп в триггер. Минимально - обёрнуть
   существующий div в `Button::new("version-stamp")` (или `control_button`)
   с `cursor_pointer`, `role`, `aria_label` и сохранить
   `debug_selector("version-stamp")`; вернуть `impl IntoElement` вместо
   `Div`. Переписать doc-комментарий: штамп теперь интерактивен.
2. Новый `ui/update_popover.rs`: функция
   `version_popover(cx) -> impl IntoElement`, строящая
   `Popover::new("version-popover")` с триггером из шага 1, якорем наверх
   (выбрать по таблице popover.rs:421-428 и подтвердить тестом),
   `appearance(true)` либо `false` + свой surface по вкусу; в `app.rs` и
   `windows/settings.rs` заменить вызов `version_stamp(cx)` на
   `version_popover(cx)` (единая точка - обе рамки получают попап).
3. Содержимое планшета (~320 px, `v_flex`):
   - Заголовок: `version_label()` (уже публичная функция).
   - Сегмент канала: повтор паттерна `channel_segment` (ButtonGroup,
     `selected_segment`), каждый сегмент - `AppState::apply(|s|
     s.commit_update_channel(channel))`; после коммита - проверка через
     паттерн `menu::check_for_updates` (см. граблю 5; немедленное
     применение канала - зона w8).
   - Чекбокс автообновления: `gpui_kit::component::checkbox::Checkbox` с
     `checked` из `AppState::app_settings().auto_update` и `on_click` ->
     `commit_auto_update` (метод w2; до его мерджа код не соберётся -
     пометить зависимость).
   - Кнопка "Update now" (`updates.update_now`): `let Some(updater) =
     platform::updater::shared(cx)` иначе открыть
     `windows::settings::open_at(SettingsPage::Updates)`; затем
     `updater.update(cx, Updater::check)` / для состояния `Available` -
     `download_and_install`, ровно как `hero_action` в updates.rs.
   - Секция "What's new": `include_str!("../../../../CHANGELOG.md")`,
     чистая функция `top_section(&str) -> Option<String>`: нормализовать
     CRLF, взять текст от первой строки `## ` до второй `## `, обрезать
     пробелы; `None`/пусто -> показать `updates.no_notes`. Ограничить
     высоту области прокруткой (`max_h` + скролл), чтобы длинная секция не
     раздувала планшет.
4. Тесты (в том же файле или в `ui/mod.rs`-тестах):
   - Юнит-тест `top_section`: CRLF, кириллица, пустой файл, одна секция,
     несколько секций (берётся верхняя).
   - `#[gpui::test]` харнесс по образцу picker.rs: собрать `AppState`
     (`Sources::in_memory(Config::ephemeral(), ...)`, `set_global`),
     открыть окно, клик по штампу, ДВА draw-прохода, затем `debug_bounds`
     для `version-popover`, селекторов каналов, чекбокса и "Update now".
   - Не трогать сеть: никакого реального check в тестах; при проверке
     поведения кнопки использовать `updater::test_support::ScriptedDriver`
     (существует, см. тесты updates.rs:562).
5. Проверка вручную: `GEARPORT_DEV_AGENT`/mock-агент, открыть главную рамку
   и рамку настроек, кликнуть штамп в обоих; глазами убедиться, что планшет
   не обрезается у нижнего края и не наезжает на window controls.

## Итог

Инфраструктура для w1 полностью на месте: `Popover`/`PopoverState` с живым
примером в репозитории, готовые `commit_update_channel`, единая точка
общего апдейтера `updater::shared`, образцовые тесты попапов и updater-драйвер
для тестов. Основные риски: зависимость от w2 (`commit_auto_update`) и w10
(новые ключи локалей), коллизия debug-селекторов с экраном настроек, два
кадра отрисовки в тестах и сохранение контракта «штамп не перехватывает
клики» только там, где он всё ещё прав (текст вокруг штампа).