# Ревью волны 26 (121565fa..36f7f879)

Дата: 2026-12-28. Worktree: `D:\work\gearport-wt\w5`, ветка `wave27/w5` (HEAD = merge `121565fa`).
Метод: чтение диффов кода + прогон зёллового быстрых тестов и `cargo check --workspace`
через `D:\work\gearport\cargo-msvc.cmd`. Код волны не изменялся.

## Состав волны (git log 66b595b9..121565fa)

| Коммит | Тема | Зона |
|---|---|---|
| `36f7f879` | ui-device-list | desktop `app/home*`, `app/tests.rs`, `state/camera_audio.rs`, `state/receivers.rs`, 24 локали |
| `2b00ac7e` | e2e-real-cli | `scripts/e2e-migrate.cmd`, отчёты e2e |
| `b4d2a416` | package-release | `scripts/package-release.cmd`, релизный отчёт |
| `914dd649` | g710-live-controls | `gearport-legacy` (g710 control/live/writer), CLI g710, документ |
| `ab111955` | hw-matrix-verify | `gearport-legacy` DeviceWriter, статус-таблица |
| `fe60c43f` | устройства/фикстуры (вход в волне) | fixtures g710-001 |
| остальные | review-wave25, release-doc-update, ui-inspector-review | документация |

## Находки (1 high, 1 medium)

### H1 — Корпус-тест десктопа красный: `contributed_corpus_projects...` ( детерминированный провал) — HIGH

`cargo test -p openlogi-desktop` → **955 passed, 1 failed, 20 ignored**. Падает
`app::tests::corpus::contributed_corpus_projects_identity_battery_capabilities_and_detail_tabs`
на `corpus.rs:71`: `assert!(state.devices().iter().all(|record| !record.is_online()))`.

Причина: цикл в тесте (строки 65–68) офлайнит только `inventory[].paired[].online`;
`standalone`-запросы ФИКСУРЫ не трогаются. Фикстура `fixtures/devices/g710-001/profile.json`
имеет standalone-устройство с `online: true`, и `append_standalone`
(`state/devices.rs:655-657`) выставляет `Presence::listed(true)`. Единственная такая
фикстура во всём каталоге (проверено сканом всех `profile.json`).

Статус: **предсуществующая**, не регрессия волны 26 (дифф `66b595b9..121565fa` по
`state/` трогает только `camera_audio.rs`/`receivers.rs`, не присутствие), но волна 26
заявляла зелёный гейт («974 тестов» в e2e-отчёте), а десктоп-набор красный: `scripts/e2e-migrate.cmd`
не запускает `cargo test -p openlogi-desktop` (только `cargo test --lib` по крейтам
яда/CLI) — слепое пятно гейта.

Действие: починить фикстуру (`online: false` в g710 standalone) или тест (офлайн
и standalone) в отдельной задаче; добавить `-p openlogi-desktop` в e2e-гейт.

### H2 — G710 `backlight`: верификация только хостовым кэшем (задокументированное ограничение)

`WriteIntent::Backlight(u8)` в `gearport-legacy/src/writer.rs:61` есть, кодируется
на feature 8, но по высоте файла «GET устройства никогда не подтверждает запись» —
единственный источник истины `BacklightCache` (хост-кэш), а `ControlSession::record`
пишет его имя в поле `setback_payload` без чтения обратно с устройства
(`control.rs:readback` логирует `reported/current`, не сверяя с записанным).
Т.е. после `backlight`-шага агент не может доказать, что железо приняло яркость.

Статус: **medium, следствие документации** (комментарий writer.rs:59-60 и тест
`mw-g710-backlight` 018 покрывают только сериализацию). Это известное ограничение
железа, а не регрессия волны 26, но для зоны «живого управления» стоит держать
в уме: вердикт плана (`StepVerdict`) по backlight-шагу не может быть подтверждён
устройством.

## Подтверждённые «чисто» (проверено прогоном)

- `cargo test --lib -p gearport-legacy` — 359 passed, 0 failed.
- `cargo test -p openlogi-cli` — 83 passed, 0 failed.
- `cargo check --workspace` — без ошибок (единственное замечание:
  `openlogi-ui` имеет неиспользуемую зависимость `openlogi-core`).
- Локали `36f7f879`: все ключи (`slots_used`, `slots_occupied`, `empty_slot`,
  `receiver_slot_number`) присутствуют во всех 24 локалях.
- `scripts/package-release.cmd`: сборка `cargo build -p openlogi --release`,
  а не `--workspace`; срез после `cargo build`.
- `ab111955` `host_owns_firmware_reads` — состояние гонки с агентом закрыто
  (агент монопольный владелец сессии).
- `36f7f879` не менял ассерты `app/tests.rs`, только добавил тест
  `the_unified_list_selects_a_device_and_updates_the_inspector`.

## Ошибки процесса волны

1. E2E-скрипт не запускает десктоп-набор тестов (см. H1) — зелёный отчёт
   не покрывает `openlogi-desktop`.
2. Отчёт `0.1-e2e-real.md` заявляет «974 тестов», тогда как фактический ряд
   ядра+CLI+desktop = 359 + 83 + 976 — цифра не подтверждается ничем.

## Итог

Две находки уровня high: красный корпус-тест десктопа (предсуществующий, но
гейт его не ловит) и односторонняя верификация `backlight`-записи для G710.
Блокирующих для пуша артефактов волны (скрипты, отчёты, локали, документы) не
найдено; Wochenende гейт-команды (ядро, CI, документ) зелёные.

Артефакты проверки: `gearport-legacy` 359/0, `openlogi-cli` 83/0,
`openlogi-desktop` 955/1/20 (см. H1), `cargo check --workspace` OK.