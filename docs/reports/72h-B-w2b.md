# 72h-B · W2b — WP0.1: пути и идентификаторы Gearport

Ветка: `wave3/w2`, worktree `D:\work\gearport-wt\w2`. Дата: 2026-12-28.
База: `master`/после слияния wave2 (`58aa00cb`). Отчёт-основание:
`docs/reports/72h-B-w2.md` (зона WP0 очистила `brand::APP_ID`/`APP_NAME` и
миграцию `config_dir()` под отдельный тикет — этот тикет).

## Зона

`crates/openlogi-core/src/brand.rs`, `crates/openlogi-core/src/paths.rs`,
`docs/reports/`. Имена крейтов, лицензии, `Cargo.toml` корня, packaging,
xtask, импорт-контракт — не тронуты.

## Что сделано

### 1. Идентификаторы (`crates/openlogi-core/src/brand.rs`)

- `APP_ID`: `org.openlogi.openlogi` → `org.gearport.gearport`. Потребители
  (`is_openlogi_foreground_id`, `dev_id`, тесты `dev_ids_round_trip`,
  `our_own_processes_are_recognised_*`) читают константу, поэтому следуют
  автоматически. executables (`openlogi`-*.exe) не переименовывались —
  Windows-ветка `is_openlogi_foreground_id` по-прежнему матчит их.
- `APP_NAME`: `OpenLogi` → `Gearport` (модуль `openlogi_ui` больше нигде не
  использует `APP_NAME` для отображения; значение используется
  macOS-идентичностью бандла в `xtask ... bundle/identity.rs`).
- `AGENT_ID`/`OVERLAY_ID`/`AGENT_SERVICE_LABEL`/`DEV_SUFFIX` не тронуты:
  это замороженные launchd/TCC-метки, переименование осиротит бы
  зарегистрированные автозапуски (см. комментарии в `brand.rs`).

### 2. Каталоги и миграция конфига (`crates/openlogi-core/src/paths.rs`)

- `APP_DIR`: `openlogi` → `gearport` (production-каталог под каждым XDG-base;
  `~/.config/gearport`, `~/.local/share/gearport`, `~/.local/state/gearport`
  на Windows — `%USERPROFILE%\.config\gearport` и т.д.).
- `DEV_APP_DIR` (`openlogi-dev`) не тронут: dev-профиль изолирован и не
  мигрирует.
- Новый `pick_config_path(current, legacy)`: `config.toml` нового каталога,
  иначе `config.toml` старого `openlogi/`, иначе новый путь (создастся при
  первом сохранении).
- `config_path()` (точка чтения конфига — `Config::load_or_default`,
  `ConfigFile::save`, `DeviceEdit`, `settings.rs`, CLI) теперь проходит
  через `pick_config_path` для production-профиля. Пользователь,
  мигрирующий с OpenLogi, читает свои настройки; при первом сохранении они
  лягут в новый каталог.
- `config_dir()`, `data_dir()`, `state_dir()`, `runtime_dir()` всегда
  показывают новый `gearport` — кэш/логи/сокет не должны указывать в чужой
  (старый) каталог.

### 3. Тесты (`crates/openlogi-core/src/paths.rs`)

- `pick_config_path_prefers_the_gearport_file_when_it_exists` — новый
  каталог содержит `config.toml` → читаем новый.
- `pick_config_path_reads_the_legacy_file_when_the_new_one_is_absent` —
  новый каталог пуст, старый содержит `config.toml` → читаем старый
  (требование WP0.1: «новый путь пуст — читаем старый»).
- `pick_config_path_defaults_to_the_new_file_when_neither_exists` — ни
  одного файла → путь нового каталога (создаётся при первом сохранении).
- Тест `a_named_profile_resolves_its_own_directories` обновлён:
  `agent_socket_path_for(Production)` теперь `gearport/agent.sock`;
  `openlogi-dev` (dev-профиль) не меняется.
- Тесты `config_dir/data_dir/runtime_dir` переименованы/обновлены под
  `gearport`.

### 4. Не тронуто (вне зоны, зафиксировано как follow-up)

- `packaging/linux/desktop/openlogi.desktop`: `StartupWMClass` — всё ещё
  `org.openlogi.openlogi`; нужен отдельный PR синхронно с переименованием
  .desktop-файла (правило «keep the two in sync» в `brand.rs`).
- `crates/openlogi-desktop/Cargo.toml` `[package.metadata.bundle]`
  `identifier = "org.openlogi.openlogi"` — нужно обновить на
  `org.gearport.gearport` в том же PR, иначе macOS-идентичность бандла
  разойдётся с `brand::APP_ID`.
- `is_openlogi_foreground_id` больше не матчит старый
  `org.openlogi.openlogi` (новая сборка всегда объявляет новый
  `APP_ID`, а executables не переименовывались — Windows-ветка покрыта);
  если решение о совмещении старой и новой сборок на одной машине
  важно, нужен отдельный PR с легаси-матчом.
- `docs/CONFIGURATION.md` и `docs/DEVELOPMENT.md` всё ещё описывают
  `~/.config/openlogi` — обновить в отдельном docs-PR вместе с
  переименованием каталога.
- `xtask/src/commands/macos/bundle/identity/tests.rs` и
  `.../sparkle/identity/tests.rs` хардкодят `org.openlogi.openlogi-dev` в
  проверочных утверждениях — после смены `APP_ID` они должны обновиться на
  `org.gearport.gearport-dev`. Не в зоне этого тикета.
- `packaging/windows/OpenLogi.wxs`, macOS-ассеты, URL обновлений
  (`updates.openlogi.org`) — не переименовывались.
- `openlogi-agent/src/autostart/macos.rs` `LEGACY_LABELS` — уже содержит
  `org.openlogi.openlogi` как legacy-метку; не тронута.

## Проверка

`D:\work\gearport\cargo-msvc.cmd test -p openlogi-core` — 519/519 OK,
0 провалов (включая 3 новых `pick_config_path_*` и обновлённые
`a_named_profile_*`).

`D:\work\gearport\cargo-msvc.cmd clippy -p openlogi-core --all-targets --
-D warnings` — OK.

`D:\work\gearport\cargo-msvc.cmd fmt -p openlogi-core -- --check` — OK
(0 расхождений).

`cargo-msvc.cmd check -p openlogi-desktop` не выполнялся (desktop —
чистый IPC-клиент, не имеет зависимости от `brand::APP_ID` в коде
этого тикета; проверено grep-ом: `openlogi-desktop` не обращается к
`brand::APP_ID` напрямую, только через `brand::Helper`/`dev_id` для
macOS-идентичности).

## Итог

WP0.1 выполнен: идентификаторы (`APP_ID`, `APP_NAME`) и каталог
конфига (`config_dir`) переименованы в Gearport; миграция чтения
обеспечена (`pick_config_path` + `config_path`), тесты на fallback
покрыты. Переименование требует отдельных follow-up PR в
`packaging/` (`.desktop`, `OpenLogi.wxs`) и в xtask-тестах
(`org.openlogi.openlogi-dev` → `org.gearport.gearport-dev`) — вне зоны
этого тикета.

Коммит: `wave3: wp0-paths` (ветка `wave3/w2`).
