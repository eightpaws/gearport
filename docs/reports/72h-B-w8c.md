# Отчёт WP0.1: брендинг `openlogi-desktop` (72h-B-w8c)

Дата: 28.12.2026. Ветка: `wave12/w8`, worktree `D:\work\gearport-wt\w8`,
HEAD до правок `f03ead82`.

## Зона и ограничения

Зона задачи: `crates/openlogi-desktop/src/**` (при необходимости
`crates/openlogi-core/src/config/**`). Файлы вне зоны не тронуты, крейты не
переименовывались, секреты не выводились. Сборка/тесты — только
`D:\work\gearport\cargo-msvc.cmd`. Ветка не пушилась, в `develop` не мержилась.

## Что проверено (карта до правок)

1. **Путь конфига уже мигрирован.** `openlogi-core::paths::config_path()`
   (`crates/openlogi-core/src/paths.rs:227`) читает старый
   `~/.config/openlogi/config.toml` через `pick_config_path()` (строки
   238-246), пока нового каталога нет; `config_dir()`, `data_dir()`,
   `state_dir()`, `runtime_dir()` указывают на `~/.config/gearport`
   (`DEV_APP_DIR = "openlogi-dev"`). И `openlogi-desktop`, и
   `openlogi-agent` уже потребляют эти функции
   (`app/menu.rs:308`, `windows/settings/about.rs:163`,
   `agent-core::flow/pairing/store.rs:189`, `agent-core::orchestrator/settings.rs:270`,
   `agent/{input_monitoring,lifecycle/armed_session,logging,tray,overlay}.rs`).
   Миграция старого пути на стороне `openlogi-desktop` не требуется — правка
   не нужна по принадлежит `core::paths` (единственный владелец), а не
   `core::config` (зона вашего тикета для правок, но тесты `core` не ломались).
2. **`brand::APP_ID` уже подключён** в `windows.rs:267`, `main_window.rs:43`,
   `ui/gallery.rs:62` (Wayland `app_id`) и `agent/src/tray.rs:727`.
3. **`brand::APP_NAME` не использовался нигде**: строка `"Gearport"` была
   захардкожена в 10 местах `openlogi-desktop` (`AD-8543`: панель,
   `menu.rs:181`, `widgets.rs:146,152-153`, `app.rs:618,677,698,704,711,722`,
   `caption.rs:136`, `about.rs:65`, `update_consent.rs:57`). Это нарушение
   «single source of truth» из `brand.rs`: «a rename touches one file».
4. **`openlogi-agent`**: старые `openlogi-*` строки в аук-коде — исполняемые
   имена/ярлыки сервисов (`AGENT_ID`, `AGENT_SERVICE_LABEL`, `Helper::*`,
   `UNIT_NAME`, `RUN_VALUE`), и `brand.rs` прямо документирует их как
   замороженные идентификаторы (переименование осиротит TCC-гранты и
   регистрации). Не трогал — вне зоны и намеренно заморожено.
5. **Аудит на старые имена/пути в `openlogi-desktop`**: других вхождений
   `Application Support`/`.config/openlogi`/`AppData`/`Library/` нет;
   оставшиеся `openlogi`-строки — это внешние сущности (префикс `OPENLOGI_*`
   в именах окружения, `openlogi.png` — имя ассета, `AssetSourcePreference::
   OpenLogi` — имя витрины ассетов, `APP_KEY_CONTEXT = "OpenLogi"` — имя
   внутреннего keymap-контекста).

## Что изменено (минимальные правки, поведение идентично)

Единственный источник продукт-имени: `openlogi_core::brand::APP_NAME`
(= `"Gearport"`). Переподключены 10 литералов:

- `app/menu.rs` — имя меню приложения (`name: APP_NAME.into()`).
- `app/widgets.rs` — `main_window_title()` (включая `format!("{} - {}", APP_NAME, …)`).
- `app.rs` — `app_title_bar()` + 6× `set_window_title(APP_NAME)`.
- `ui/caption.rs` — подпись Windows-заголовка.
- `windows/main_window.rs` — `main_titlebar_options(APP_NAME)`.
- `windows/settings.rs` / `windows/settings/about.rs` — заголовок About
  (`pub(super)`-реэкспорт `APP_NAME`).
- `windows/update_consent.rs` — заголовок окна согласия.

Импорты `openlogi_core::brand::{APP_ID, APP_NAME}` добавлены там, где нужно;
`settings.rs` реэкспортит `APP_NAME` для `about.rs`.

## Тест

Добавлен `windows/main_window.rs::tests::the_main_window_advertises_the_shared_brand_identity`
(`#[gpui::test]`): строит `window_options()` и утверждает, что `AppOptions::app_id`
= `brand::APP_ID` и `titlebar.title` = `brand::APP_NAME`. Если кто-то снова
впишет литерал в `window_options()`, тест падает.

## Проверка (только `D:\work\gearport\cargo-msvc.cmd`)

- `cargo-msvc.cmd check -p openlogi-desktop` — OK (единственное
  предупреждение — `openlogi-permissions` из `Cargo.toml`, оно было до
  правок, не в зоне).
- `cargo-msvc.cmd test -p openlogi-desktop` — 945/946 проходят; новый
  тест отдельно `'PASS'`. Единственный сбой —
  `app::tests::corpus::contributed_corpus_projects_identity_battery_…`
  (утверждает «все устройства оффлайн») — воспроизводится на чистом
  `HEAD` (`git stash` + тот же тест: тот же сбой), т.е. до этой задачи и не
  связан с брендингом; не чинил (вне зоны задачи, чужой сбой).
- `cargo-msvc.cmd clippy -p openlogi-desktop --all-targets` — проходится
  с `-D warnings` (только замечания манифеста, не кода).

## Итог

- Миграция старого пути конфига — уже зроблена в `core::paths`, потребляется
  и `openlogi-desktop`, и `openlogi-agent`; правок не потребовалось.
- `brand::APP_ID` — уже подключён.
- `brand::APP_NAME` — подключён в 10 местах `openlogi-desktop`; имя
  продукта теперь拥有一个 источник.
- Коммит: `wave12: desktop-brand-wire`.