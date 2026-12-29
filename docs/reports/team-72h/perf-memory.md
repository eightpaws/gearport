# 72h. Производительность и память - аудит (0.1.x, Windows, ПК владельца)

Дата: 2026-12-29. Ветка `wave53/w6`. Роль: инженер производительности и памяти Rust/GPUI.
Метод: только чтение кода; ни сборок, ни правок, ни пушей. Все ссылки - файл:строка, проверены grep/sed по этому дереву.
Контракт плана: `C:\Users\Greensneak\Documents\Gearport\plan-72h-0.1.x.md`, раздел 0.1-B8.

## 0. Что уже хорошо (не трогать)

- Профиль релиза уже оптимальный: `[profile.release] lto = "fat"`, `codegen-units = 1`, `strip = "symbols"` (`Cargo.toml:185-188`); `opt-level = 3` по умолчанию.
- IPC-клиент поднимается ДО окна (`main.rs:104-108`), агент стартует параллельно - окно не ждёт устройств.
- Скан камер идёт в `background_executor()` (`runtime.rs:211-217`), UI-поток не блокируется; у агента на Windows камера-вотчер инертен (`watchers/camera.rs:101-104` - на не-macOS `spawn` отдаёт мёртвый канал).
- `swr` без периодического refresh: `refresh_interval: None`, `gc_time = 1 час` (`services/assets/queries.rs:49-50`) - тянет только по событию.
- Кэш глифов ограничен по байтам, LRU-вытеснение источников протестировано (`images.rs:1566` `decoded_source_cache_evicts_lru_instead_of_clearing_all`).
- Апдейтер не поллит: один запрос к GitHub-релизу за запуск (`platform/updater.rs:18,297`).

## 1. Реалистичность бюджетов (ПК: 5950X, 64 ГБ, 4060 Ti, Windows)

| Бюджет | Вердикт | Почему |
|---|---|---|
| Холодный старт до окна <= 3 с | Достижимо | Дороже всего: пролог 43 МБ `target/release/openlogi-desktop.exe` + `gpui_kit::init` (шрифты/D3D) + 16 GPUI-сущностей в `AppView::new` (`app.rs:360-386`). Инвентарь к окну не привязан - окно рисуется с заглушкой. |
| Отклик UI <= 100 мс | Достижимо | На 2-4 устройствах `refresh_inventories` / `build_device_list` на UI-потоке - единицы мс; сравнение `shows_as` отсекает лишние перерисовки. Риск - первый кадр после старта (декод PNG в фон-потоке, но `ScaledImage` подгружает асинхронно, `app/home.rs:630`). |
| RAM: рабочий набор <= 150 МБ, private <= 100 МБ | Под вопросом, скорее всего Пройдёт | `ScaledImageCache` ограничен по КОЛИЧЕСТВУ слотов (128/64/32, `images.rs:515-517`), не по байтам; при высотах карточек ~300 px и `GALLERY_CARD_MAX_W` худший случай ~100-140 МБ на слоты+источники - впритык. Требует замера, не расчёта. |
| CPU <= 1% в простое | Погранично | Единственная периодическая нагрузка - скан камер раз в 2 с (`CAMERA_SCAN_PERIOD`, `runtime.rs:33`): COM-перечисление DirectShow + `list_microphones`/`list_headsets` (MMDevice, `openlogi-camera/src/inventory.rs:225,244`). Плюс `binary_watch` раз в 10 с (`binary_watch.rs:47`) и heartbeat `OBSERVE_HOLD = 20 с` (`ipc.rs:679`). Скорее всего <1%, но это надо измерить. |
| Кадр <= 200 мс | Достижимо | 4060 Ti; канвас- квады карточек малы; главный риск - Первая загрузка изображений (см. выше). |

Важная поправка к черновику плана: `check_for_updates` и `auto_install_updates` по ДЕФОРТУ ВКЛЮЧENЫ (`openlogi-core/src/config/settings.rs:180-190,499-501`), а не выключены. Значит каждый запуск - один сетевой запрос к GitHub (фон, не блокирует кадр), а при наличии нового релиза - загрузка MSI и staging. Для 72-часовой поставки на ПК владельца это надо либо выключить в конфиге, либо принять как есть (решение - за владельцем).

## 2. Где живёт стоимость

### 2.1 Старт (UI-поток, до первого кадра)

`main.rs:57-186` (`main`):
1. `windows_subsystem = "windows"` в релизе (`main.rs:11-14`) - без консоли.
2. `init_tracing()` (`main.rs:66`, `188` -> `init_stderr`) - на Windows с windows-субсистемой stderr отбрасывается, дёшево.
3. `single_instance::acquire(Gui)` (`main.rs:75-85`) - файловый лок + лог владельца.
4. `ConfigFile::load_or_default()` (`main.rs:87`) - маленький TOML-файл.
5. `i18n::apply(...)` (`main.rs:100`) - атомарный выбор локали; каталоги 24 локалей, 2.9 МБ, вкомпилированы в .rdata (`crates/openlogi-ui/locales/`, `du -sh` = 2.9M).
6. `ipc::spawn()` (`main.rs:104`) - отдельный поток с current-thread рантаймом; подключение к сокету агента.
7. `app.run(...)`: `gpui_kit::init(cx)` (~`main.rs:138`) - шрифты/GPU, самый тяжёлый шаг; `theme::register_builtin_themes` (`main.rs:139`) - парсинг JSON тем; `app::menu::install`.
8. `platform::updater::install` (`main.rs:155`; `platform/updater.rs:245-298`) - конструирует движок; при `check_for_updates = true` (дефолт) стартует фоновая проверка - сеть, не UI.
9. `platform::installation::install` (`main.rs:156`) - чтение установочного маркера.
10. `initial_config.app_settings.app_icon.restore()` (`main.rs:161`) - на Windows инертен.
11. `runtime::spawn(...)` (`main.rs:172`; `runtime.rs:124`) -> `initialize_window_and_state` (`runtime.rs:78-121`): `AppState::new` с пустым инвентарём (дёшево), `SwrClient` без сети, `windows::main_window::open(cx)` (`runtime.rs:111`), опц. окно согласия на апдейты (`runtime.rs:113-119` - не показывается, т.к. `check_for_updates` по дефолту true).
12. `AppView::new` (`app.rs:337-469`) - до первого кадра создаёт 17 GPUI-сущностей: `MouseModelView`, `ActionRingPanel`, `FunctionRowView`, `DisableKeysPanel`, `DpiPanel`, `SmartShiftPanel`, `MomentumPanel`, `LightingPanel`, `CameraPreview`, `CameraControlsPanel`, пресеты и линза камеры, `LightPanel`, `AudioPanel`, `MacrosPanel`, `InputState` (поиск), `ProfileIconCache::default()`, `AppCatalogPicker::new` (`app.rs:386`). Все - независимо от типа подключённого устройства.

Фоновые пути старта (не блокируют UI): `std::thread::spawn(assets::cleanup_legacy_glow_pngs)` (`runtime.rs:147`), загрузка `AssetResolver` и скан камер в `background_executor()` (`runtime.rs:190-217,225-231`).

### 2.2 Idle (периодические источники)

- Скан камер: `CAMERA_SCAN_PERIOD = 2 с` (`runtime.rs:33`), тик `runtime.rs:207-217`; тело - `openlogi_camera::enumerate_cameras()` + `state::CameraAudio::scan()`; protective: не плодит тики активнее (`!cx.windows().is_empty()` - скан только при открытом окне, `runtime.rs:211`).
- `binary_watch`: `metadata` раза 10 с (`crates/openlogi-agent/src/binary_watch.rs:47`).
- Апдейтер: один GitHub-запрос за запуск, без поллинга (`platform/updater.rs:18,297`).
- Heartbeat агента: `OBSERVE_HOLD = 20 с` (`crates/openlogi-ipc/src/ipc.rs:679`); на тике - клон снапшота (`observable.rs:149-151`) + дёшевый `apply_snapshot`.
- Хук Windows: `WH_MOUSE_LL` + `WH_KEYBOARD_LL` (`openlogi-hook/src/lib.rs:7,574-575`); на каждое движение мыши - решение о ремэпе; в простое ~0.

### 2.3 RAM

- `ScaledImageCache`: `MAX_SCALED_CACHE_ENTRIES = 128`, `MAX_DECODED_SOURCES = 64`, `MAX_FALLBACK_ENTRIES = 32` (`services/assets/images.rs:515-517`) - счёт-, не байт-лимит. `prepare_device_image` (`images.rs:231-259`) ресайзит `Lanczos3` в `u32::MAX` x height; высота слота определяется размером карточки (`GALLERY_CARD_MAX_W`, `app/home.rs:138`), оценка ~300-400 px => ~0.5-1 МБ на слот; 128 слотов ~64-128 МБ в худшем случае. Это главный кандидат на выход за private <= 100 МБ.
- `runtime.rs:496-497`: `self.inventories.clone_from(&snapshot.inventory)`, `self.standalone.clone_from(...)` + `AppState::store_inventory_snapshot` (`state/agent.rs:33,204-206` - `last_ready_inventory = inventory.to_vec()`) - 2-3 копии инвентаря одновременно. При 2-4 устройствах - единицы КБ; масштабируется линейно, но мала.
- `AgentSnapshot` (`ipc.rs:334`) клонируется целиком на каждый `observe` (`observable.rs:149-151`: `self.tx.borrow().snapshot.clone()`).
- Статика в .rdata: 24 локали (2.9 МБ), `gearport-advice/data` 448 КБ, иконки. Платится page-in при старте, не постоянным RAM. Бинари: desktop 44.5 МБ, agent 25 МБ (релиз, `target/release`).
- `GLYPH`-кэша в дереве нет (grep пуст) - не учитывать.

### 2.4 UI-поток на снапшот

`runtime.rs:496-527`: `refresh_inventories` -> `build_device_list` -> сравнение `shows_as`; `if changes.inventory_ready { AppState::load_current_device_reads(cx) }` (`runtime.rs:520-522`) - 10 `ensure_*` (`services/device_reads.rs:176,230,339,395,491,625...`), каждый = проверка `self.<kind>.get(&key)` + `route` - дёшево, но вызывается на КАЖДОМ Ready-снапшоте, включая 20-с heartbeat. `retry` - до 3 попыток с бэкоффом (`device_reads.rs:45-47`), не лавина. Персист конфигурации - синхронный `file.save` на UI-потоке (`state/config.rs:130-150`, дёргается из `state/inventory.rs:116` `persist_config("device identity")`).

## 3. Топ-10 узлов (файл:строка -> гипотеза)

1. `app.rs:360-386` (`AppView::new`) - 17 сущностей до первого кадра, все, независимо от устройства. Гипотеза: ленивое создание по вкладке снимет десятки мс и часть RAM старта.
2. `runtime.rs:33,207-217` - скан камер 2 с: DirectShow + MMDevice COM каждые 2 с. Гипотеза: замедлить до 5-10 с или событийный триггер (`WM_DEVICECHANGE`), чтобы срезать доли CPU в простое.
3. `images.rs:515-517` - кэш слотов ограничен по количеству, не по байтам. Гипотеза: при большой галерее/высоких карточках private bytes > 100 МБ; нужен байтный бюджет + вытеснение.
4. `state/config.rs:130-150` + `state/inventory.rs:116` - синхронная запись `config.toml` на UI-потоке при каждом изменении инвентаря. Гипотеза: короткий stall; вынести в фон (атомарный `.tmp` + `rename` уже есть в `gearport-guard`, но не здесь).
5. `runtime.rs:496-497` + `state/agent.rs:204-206` - 2-3 копии инвентаря. Гипотеза: лишние клоны; убрать одну копию, если замер покажет вклад.
6. `observable.rs:149-151` - полный клон `AgentSnapshot` на каждый observe. Гипотеза: архитектурно так задумано (heartbeat), объём мал; не чинить без замера.
7. `runtime.rs:520-522` - `load_current_device_reads` на каждом Ready-снапшоте, включая heartbeat. Гипотеза: пульсировать только при реальном изменении инвентаря.
8. `main.rs:57-186` - порядок старта: конфиг/локаль/апдейтер-конструктор до `app.run`. Гипотеза: единицы мс, но это хвост холодного пути; после замера решить, стоит ли двигать.
9. `platform/updater.rs:297` + `settings.rs:499` - апдейтер по дефолту ВКЛЮЧЁН: сетевой запрос при каждом запуске (+ авто-установка). Гипотеза: для 72-часовой поставки на ПК владельца - выключить в конфиге или принять; это решение владельца, не оптимизация.
10. Размер бинарей (44.5 / 25 МБ) - .rdata (2.9 МБ локалей, 448 КБ advice, иконки). Гипотеза: срез .rdata (локали 24 -> 3-4) уменьшит page-in при старте; чистая полировка, делать после P0.

НЕ узкое место (проверено): скан камер при закрытом окне (`runtime.rs:211`), `binary_watch` (10 с, `stat`), апдейтер (один запрос, без поллинга), `swr` (нет `refresh_interval`), хук в простое (событийный), камера-вотчер агента на Windows (мёртвый канал, `watchers/camera.rs:101-104`).

## 4. Инструментирование (без облака)

### 4.1 Уже есть

- `OPENLOGI_LOG` / `RUST_LOG`, дефолт `info` (`openlogi-core/src/env.rs:19`; `init_tracing` -> `init_stderr`, `main.rs:188`). На Windows-релизе stderr не виден - для логов нужен файл (у агента уже есть: `agent.<date>.log`, `MAX_LOG_FILES = 7`, `crates/openlogi-agent/src/logging.rs:14`).
- `decode_count(path)` (`images.rs:974`) - счётчик декодов на путь; готовая точка для проверки гипотезы 3 без кода.
- `debug_assertions`-путь в апдейтере пишет разрешённый путь агента (`platform/updater.rs`).

### 4.2 Что добавить (волна с кодом, не сейчас)

- `GEARPORT_PERF=1` -> `tracing::info!` + `elapsed_ms` по маркерам: `main` (конфиг, i18n, `ipc::spawn`), `initialize_window_and_state`, `AppView::new` (по панелям), первый `apply_snapshot`, первое `scaled_render_image`.
- GUI-файловый лог на Windows (по образцу агента) - иначе на windows-субсистеме логи не прочитать.

### 4.3 Windows-тулзы (без кода)

- RAM: `Get-Process openlogi-desktop | Select WorkingSet64, PrivateMemorySize64`; либо `typeperf "\Process(openlogi-desktop)\Working Set" -si 1` и `"...Private Bytes"`.
- CPU: `Get-Counter "\Process(openlogi-desktop)\% Processor Time", "\Process(openlogi-agent)\% Processor Time"`.
- Трассировка старта/GPU: `wpr.exe -start GeneralProfile -filemode` / `wpr.exe -stop out.etl` + WPA - единственный честный способ увидеть page-in и инициализацию D3D.
- Проверка живого инвентаря перед замером: `openlogi list --json` (агент-снапшот, дёшево).

### 4.4 Бench-скрипт (предложить в волне с кодом: `scripts/perf-smoke.ps1`)

1. Idle без окна: 5 мин, `Get-Counter` по обоим процессам - базовый CPU/RAM агента.
2. Запуск `openlogi-desktop.exe` с `GEARPORT_PERF=1`, лог в файл; мерить до маркеров "первый кадр" / "первый снапшот".
3. 5 мин простой с открытым окном - среднее CPU/RAM.
4. 2 мин UI (клик по карточке, вкладки, навигация) - кадры через WPR.
5. Итог: CSV `time,working_set,private_bytes,cpu_pct` + маркеры фаз.

## 5. Задачи (приоритет / часы / критерии)

P0 - замер (ночью, без владельца; нужна только эта машина):
- [1-2 ч] `scripts/perf-smoke.ps1` + прогон: idle 5 мин (окно закрыто), 5 мин (окно открыто), 2 мин UI. Критерий: CSV + 4 цифры (WS, PB, CPU, мс до первого кадра) на текущем дереве.
- [1 ч] Доста́ть `decode_count` / размеры кэша в отладочный вывод (`OPENLOGI_LOG=debug` или временный лог). Критерий: одна строка с числом декодов и числом слотов на 2-4 устройствах.

P1 - правки (проверка на живом ПК владельца - нужен G710 и приёмник):
- [2-4 ч] `CAMERA_SCAN_PERIOD` 2 с -> 10 с или `WM_DEVICECHANGE` (`runtime.rs:33,207-217`). Критерий: CPU в простое <= 1%, поведение скана не регрессировало.
- [2-3 ч] Байтный бюджет `ScaledImageCache` (`images.rs:515-517`): `MAX_TOTAL_BYTES` + вытеснение по байтам. Критерий: `private_bytes <= 100 МБ` при полном кэше (128+64+32).
- [3-4 ч] Ленивые панели `AppView::new` (`app.rs:360-386`): строить галерею и статус сразу, остальное - при открытии вкладки. Критерий: мс до первого кадра <= текущее - 30% по `GEARPORT_PERF`-маркерам.
- [1-2 ч] `load_current_device_reads` только при changed-инвентаре (`runtime.rs:520-522`). Критерий: на heartbeat - ноль `ensure_*`.

P2 - полировка (после P0/P1, только если P0 показал отклонение):
- [2-3 ч] Срез .rdata: локали 24 -> 3-4. Критерий: релизный exe < 30 МБ, локали не регрессировали.
- [1-2 ч] Убрать один клон инвентаря (`runtime.rs:496-497` + `state/agent.rs:204-206`).
- [1 ч] Асинхронный персист `config.toml` (`state/config.rs:130-150`).

Решение владельца (не оптимизация, но влияет на старт): `check_for_updates`/`auto_install_updates` по дефолту true (`settings.rs:499-501`) - сетевой запрос GitHub при каждом запуске + возможная авто-установка MSI. Для поставки на ПК владельца выключить в `config.toml` или согласовать.

## 6. Ночью без владельца / живой ПК

Ночью (эта машина, без живого G710):
- `cargo build --release -p openlogi-desktop -p openlogi-agent` (из корня репо; при devenv - `direnv exec .`).
- `cargo test -p openlogi-desktop -p openlogi-agent -p openlogi-core`.
- Прогон на агент-моке: `cargo run -p openlogi-agent --bin openlogi-agent-mock` (покажет пустой инвентарь - годится только для проверки UI-пути, не для CPU с железом).
- `GEARPORT_PERF` + `wpr` - старт/простой без железа.

Живой ПК (владелец):
- Замер с реальным G710 (BT) и приёмником: инвентарь, хук, ремэп.
- CPU хука при реальной работе мыши (`WH_MOUSE_LL` на каждое движение).
- Конфликт с G HUB (план 0.1-C, `Detection.state == "conflict"`).
- Tray, автозапуск, перезапуск агента после обновления.

## 7. Итог

- Бюджеты 3 с / 100 мс / 200 мс - реалистичны. 150/100 МБ - проверяемо только замером; главный риск - кэш слотов по количеству, не по байтам. 1% CPU - погранично; главный донор - скан камер 2 с.
- Код экономный: фон вместо блокировки UI, `swr` без поллинга, апдейтер без поллинга (но ВКЛЮЧЁН по дефолту), глифы по байтам, heartbeat 20 с.
- Три действия с наибольшим эффектом без смены архитектуры: байтный бюджет `ScaledImageCache`, период скана камер, ленивые панели `AppView::new`.

Файлы-свидетельства:
- `crates/openlogi-desktop/src/runtime.rs:33,78-121,124,147,156-237,339-372,496-527`
- `crates/openlogi-desktop/src/app.rs:337-469`
- `crates/openlogi-desktop/src/main.rs:11-14,57-186`
- `crates/openlogi-desktop/src/services/assets/images.rs:231-259,515-517,974,1566`
- `crates/openlogi-desktop/src/state/config.rs:130-150`; `state/inventory.rs:116`; `state/agent.rs:33,204-206`
- `crates/openlogi-ipc/src/ipc.rs:334,679`; `crates/openlogi-agent-core/src/observable.rs:149-151`
- `crates/openlogi-agent/src/binary_watch.rs:47`; `tray_windows.rs:73,114`; `main.rs:70-80`; `logging.rs:14`
- `crates/openlogi-hook/src/lib.rs:7,574-575`
- `crates/openlogi-camera/src/inventory.rs:225,244`
- `crates/openlogi-core/src/config/settings.rs:180-190,499-501`; `platform/updater.rs:18,245-298`
- `Cargo.toml:185-188`