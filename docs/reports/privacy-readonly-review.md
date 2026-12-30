# Приватность и read-only: обзор камеры, `devices --json` и `migrate`

Дата: 2026-12-28. Ветка: `wave17/w7`. Область действия: `gearport-camera`
(инвентаризация), `gearport-cli devices` (JSON/таблица), `gearport-migrate`
(поиск, план, конвертация, применение) и сопутствующие пути логирования /
записи на диск. Код не менялся.

## Краткий итог

Критических или серьёзных утечек данных нет. Три поверхности действительно
являются неизменными по построению, политика маскирования серийных номеров
реализована и задокументирована, миграция не читает и не записывает лишнего.
Зафиксированы три открытых риска и несколько пояснительных заметок (ниже).

### 1. `gearport-camera`: сбор «сырых» приватных полей — by design, маскировка на стороне потребителя

- `crates/gearport-camera/src/inventory.rs:129-155` — `list_cameras()` возвращает
  `CameraInfo` c полями `unique_id`, `serial`, `usb_link`; `list_microphones()`
  возвращает `AudioEndpointInfo` c `id`, `device_path`; `list_headsets()`
  возвращает `HeadsetInfo` c `device_path` (PnP путь USB-интерфейса).
- Это задокументировано и согласовано с `docs/specs/camera-audio-info.md`:
  крейт намеренно не решает nowhere-вопрос маскировки; в шапке файла
  (строки 10-12) это описано прямо: «Private fields (`unique_id`, `serial`,
  `device_path`) are returned raw here; suppressing them for JSON is the
  caller's `SerialPolicy` job».
- Фактический наблюдатель — `gearport-cli devices` — действительно маскирует:
  `SerialPolicy::Suppress` (по умолчанию) обнуляет `serial`/`unique_id`,
  `--redact-serial` печатает `<redacted>`, `--include-private` — явное
  диагностическое исключение. Тесты `crates/gearport-cli/src/cmd/devices.rs:1161-1225`
  покрывают все три политики.
- Риск (низкий): маскировка живёт только в CLI-проекторе. Любой другой
  потребитель `CameraInfo`/`AudioEndpointInfo`, который сериализует их
  напрямую (например, будущий UI-код, пишущий в дамп), сам ответственен за
  вызов `project_private_fields`. В текущем дереве потребителей с
  сериализацией наружу нет; `gearport-desktop`/`tray` используют только
  `name`, `unique_id` как ключ и индикатор `in_use` — MFC/имена в меню
  (см. `crates/gearport-agent/src/tray.rs:599-620`).

### 2. `devices --json`: политика серийников подтверждена

- `crates/gearport-cli/src/cmd/devices.rs:174-215` — `DeviceRow` всегда
  несёт ключ `serial` (значение `null` под `Suppress`, чтобы потребитель
  мог отличить «скрыто» от «нет данных»).
- `mask_serial` (строки 89-95) реализует три режима; `with_policy`
  переписывает только `serial` (строки 334-339).
- Табличный режим (`print_rows`, строки 542-559) не печатает серийники
  вообще — только категорию, имя, VID/PID, транспорт, батарею.
- Одноразовые события `eprintln` сообщают только источник (`agent`/`direct`)
  и ошибку сканирования.

### 3. `migrate`: редко [], `serialNumber` не читается, сикрет-поля маскируются

- `crates/gearport-migrate/src/plan.rs:26-40` — `TABLE_WHITELIST` ограничивает
  чтение таблиц `data` и `snapshots` конкретными колонками; `BLOB_KEY_WHITELIST`
  ровно `devices/known` и `profiles`; `DEVICE_FIELD_WHITELIST` = `modelId`,
  `baseModelId`, `type`, `signature`. Комментарий и тест (строка 698)
  подтверждают: `serialNumber` не читается в принципе.
- `signature` (игрушечное значение из тестов) — секретное по
  `secrets.rs::name_is_secret` (подстрока `signature`) и в план попадает
  только как `"[СЕКРЕТ - замаскирован, str, sha256:<12 hex>]"`
  (`mask_value`, строка 258): 12 hex-символов SHA-256 — дедуп-отпечаток,
  не значение. Тест `signature is masked` проверяет, что «SIG-SECRET-VALUE»
  не просачивается в отчёт.
- `secrets.rs:8-40` — блэклист (15 подстрок + 4 точных совпадения) отсекает
  имена вроде `serial*`, `token`, `passw`, `email`, `account`, `apikey`,
  `oauth`, `bearer`; нормализация игнорирует регистр и не-буквенно-цифровые
  символы, так что `SERIALNUMBER` и `serial-number` тоже ловятся.
- `detect` (отчёт `detect.rs:29-77`) возвращает только структуру
  `SilentModeMarkers` (числа аналитики), пути, размеры/`sha256` файлов и
  версии; значения секретов не текстуются.
- LGS (`lgs/windows.rs:22-53`) — то же правило для реестра: `other_names`
  может попасть в отчёт только по имени (без значения), а секретное имя
  не эхоится вовсе (`Class::Other` против `Class::Secret`).
- Запись: `apply` пишет только в песочницу (явный аргумент `--sandbox`)
  и отказывает, если цель пересекается с реальным конфиг-каталогом;
  `convert` пишет только в `--out`, тоже с проверкой
  `sandbox::real_config_dirs()` (`crates/gearport-cli/src/cmd/migrate.rs:291-300`).
  `backup` копирует `settings.db`+WAL/SHM и записывает только в пользовательский
  `--dest` c `--force`-порядком и повторным хэшем (`gearport-migrate/src/backup.rs`).
  `wal.rs` только читает кадры, ничего не пишет.

### 4. Сетевые выходы

- `gearport-assets`: только `GET` на `assets.gearport.org` (индекс + файлы
  с SHA-256-верификацией), клиент фиксирует `User-Agent`; `POST`/`upload`
  в крейте нет.
- `update_feed.rs` — только чтение манифеста канала; `updates.gearport.org`.
- `gearport-flow` — mDNS:mDNS-браузинг анонсирует имя машины
  (`gethostname`) в локальной сети (только при включённой функции).

### 5. Логирование

- `gearport-core::logging::init_stderr` — только `stderr`, `EnvFilter`
  (`GEARPORT_LOG`, дефолт `info`); файл не ведётся.
- `gearport-agent::logging::init` — `agent.<date>.log` в `state_dir`
  (XDG), роллирование по дням, `max_log_files = 7`; `tracing` в агенте
  не печатает серийники (`grep` по `tracing::*` и `serial`/`unit_id`
  не даёт ни одного события с этими значениями).
- `gearport-hid::probe_cache` — JSON `probe-cache.json` в `data_dir`,
  только `unit_id` (железный) для `Bolt`-ключей; `Unifying`/`Direct`
  не персистятся (`gearport-device/src/inventory/persist.rs:119-128`).

### 6. Открытые риски (зафиксировано, не устраняется в этом отчёте)

1. **`redact_home` не работает на Windows.** `gearport-desktop/src/services/diagnostics.rs:184-192`
   берёт `std::env::var_os("HOME")`; на Windows `HOME` не задан, поэтому
   `C:\Users\<имя>\...` попадает в диагностический отчёт целиком.
   Реальная альтернатива — `USERPROFILE`. Отчёт пользовательский, но
   этоимя пользователя всё равно покидает машину.
2. **Ключи `config.toml` содержат серийник прямого/RAW-устройства.**
   `DeviceStableId::from_parts`/`DeviceIdentity::from_parts`
   (`crates/gearport-core/src/device_order.rs:79-85, 93-114`) строят
   `serial:` ключ, и он может стать ключом записи в локальном
   `config.toml`. Это локальный файл, но по духу контракта
   `devinfo-contract.md` — тоже персонифицирующее поле.
3. **Дружественные имена аудиоточек не под режимом `Suppress`.**
   `camera_audio.microphones[].name` (и `headsets[].name`) открыто
   печатаются — в них может быть «Микрофон (Ирина)» и т.п. Это
   дефолтное поведение JSON-контракта; если хочется строгости,
   стоит либо расширить `ENDPOINT_PRIVATE_FIELDS`, либо добавить
   отдельный флаг для имён.

### 7. Что подтверждено прогоном

- `cargo-msvc.cmd test -p gearport-cli --lib cmd::migrate` — 45/45
  прошли (поиск, план, время жизни, запись в песочницу, отказ на
  невалидные пути).
- `cargo test -p gearport-cli devices` — политика серийников,
  маскировка камеры-аудио, срез полей строки (см. историю прогонов
  волны 15 и текущие тесты `devices.rs`).

## Вывод

Инвентаризация камеры, JSON-проектор `devices` и мигратор не собирают
лишних персональных данных, не пишут серийники в большие файлы логов и
не делают сетевых выходов, кроме явных `GET`-_FS. приведены выше
(три открытых пункта — OS-специфика редкации, ключи конфига с
серийником, открытые display-имена).