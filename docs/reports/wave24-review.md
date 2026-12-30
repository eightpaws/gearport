# Ревью волны 24 (2026-12-28)

Ревьюер: wave25/w5 (изолированный worktree). Диапазон: `69473ea0..e566fac0`,
пять коммитов:

| Коммит | Тема | Файлы |
|---|---|---|
| `e7038881` | msi-gearport-exe | `packaging/windows/Gearport.wxs`, `docs/reports/0.1-msi.md` |
| `c8c01cca` | review-wave23 | `docs/reports/wave23-review.md` |
| `7a0044b4` | g710-live-backend | `crates/gearport-legacy/src/live.rs` (+383), `crates/gearport-legacy/src/lib.rs` (+21), `crates/gearport-legacy/examples/g710_live.rs` (+87), `docs/reports/hw-g710-live.md` (+107) |
| `a841504d` | g502-device-fields | `crates/gearport-cli/src/cmd/{devices,device_id}.rs` (+283), `docs/reports/hw-g502-fields.md` (+97) |
| `50e83dc4` | c310-microphone-fix | `crates/gearport-camera/src/inventory.rs` (+168), `docs/reports/hw-c310-mic.md` (+82) |

Вердикт по коду волны: **критических и блокирующих дефектов не найдено**.
Ниже — два высочайших риска (требуют подтверждения на железе), два средних
замечания и результаты проверки на утечки.

## High — требует подтверждения

### H1. `enrich_firmware` открывает устройство напрямую, даже когда инвентарь получен от агента

`devices.rs::run()` вызывает `collect()` (строка 251), затем безусловно
`enrich_firmware(&mut rows, &inventories)` (строка 270), и только потом
различает `source == "direct"` / `"agent"` для вывода. При запущенном агенте,
который держит HID-хэндлы обоеднований, прямой `gearport_hid::dump_firmware_entities`
(стр. 370-373) лезет к тому же устройству вторым открытием. На Windows это
обычно допустимо (shared read), но в лучшим случае — лишнее isOpen без
гарантии эксклюзивности; в худшем — конфликт с сессией агента. Рекомендация:
гейтить обогащение на `source == "direct"` или явно описать поведение при
`"agent"` в документации. Отчёт `hw-g502-fields.md` этот сценарий
(агент запущен) не покрывал.

### H2. `live.rs` — единственный непроверенный на живом подключении путь

`probe_g710_live` — windows-gated (`#[cfg(windows)]`), тест помечен
`#[ignore]`, в CI не гоняется; логика `decode_record`/`decode_live_record`
покрыта чистыми юнит-тестами, но сам проб целиком зависит от железа.
Код корректен статически: чтение только `read_feature_report` (`f00.1.0`),
`BufReader<...>` без утечек, `drop(device)` перед выходом, `todo!()`/
`#[ignore]`-заглушек внутри рантайма нет. Риск: непроверенный на железе
командный путь в боевом крейте (заявлен как готовый, но в CI не исполняется).
Митигирует то, что крейт windows-gated и по умолчанию (`default-workspace`).

## Medium

### M1. CI по-прежнему кладёт в MSI файл `gearport.exe` под именем `gearport.exe`

`Gearport.wxs` (коммит `e7038881`) переименовывает устанавливаемый файл
в `gearport.exe`, но `.github/workflows/build.yml` (строки 810-813)
передаёт `-d CliExeFile="$(...)\gearport.exe"` — бинарь-обёртку `gearport`.
Функционально обёртка тонкая (вызывает `gearport_cli::main`), но имя продукта
в MSI и имя файла в CI разошлись. В `docs/reports/0.1-msi.md` это
признано отложенным («подключение CI — отдельная волна»); зафиксировать
как техдолг, не баг.

### M2. Документация всё ещё обучает `gearport`

`docs/USAGE.md`: `grep -c gearport` = 0, `grep -c gearport` = 51.
`README.md`/`DEVELOPMENT.md` — упоминаний `gearport` нет. Если rename
предполагал смену команды для пользователя, волна его не довела до
документации; если нет — это осознанный техдолг MSI-волны (см. M1).

## Утечки (проверено)

- Секреты/ключи/креденшелы в диффе `69473ea0..e566fac0` — **не найдены**.
  Прогон по `AKIA|BEGIN|PRIVATE KEY|Bearer |sk-|ghp_|xox|://|password|api_key|
  token|secret` — только ловушки на англ. словоформы в коде (например
  `let mut state = ...`-строки и `receiver.unique_id`-поле), не значения.
- `4F4C5201` — существующий фикс-приёмник из спецификации
  (`docs/specs/devinfo-contract.md`), используется в тестах `devices.rs`
  как синтетический `unique_id`, не новый секрет; тот же паттерн был
  проверен в волне 23 и признан приёмлемым.
- В тестах `inventory.rs` зафиксирован реальный instance-path C310
  (`{1}.USB\VID_046D&PID_081B&MI_02\7&17733897&0&0002`) — это публичный
  VID/PID Logitech плюс путь порта, не серийник и не секрет; в отчёте
  `hw-c310-mic.md` он используется как источник данных. Риск минимальный,
  но стоит иметь в виду: identifiers из чужих окружений в тестах — это
  витрина продакшн-железа мейнтейнера, а не синтетика.

## Проверка (все прогоны через `D:\work\gearport\cargo-msvc.cmd`)

- `cargo test -q -p gearport-legacy` — ok, 0 failed (включая док-тесты;
  1 `#[ignore]` на живой G710+ — ожидаемо).
- `cargo test -q -p gearport-cli` — **325 passed, 0 failed**.
- `cargo test -q -p gearport-camera` — **84 passed, 0 failed, 1 skipped**;
  новый `c310`-тест `probe_capture_endpoint_property_stores` помечен
  `#[ignore]` (нужно живое устройство), синтетические
  `strips_only_the_audio_engine_index_prefix` /
  `reported_device_paths_are_bare_instance_ids` — прошли.
- `cargo clippy -p gearport-legacy -p gearport-cli -p gearport-camera
  --all-targets -- -D warnings` — **exit 0**, предупреждений от кода нет
  (единственный warning — `unused field description in workspace.package`,
  не из этих крейтов).
- Созданы `cargo check`-совместимые зависимости: `futures`, `futures-lite`,
  `gearport-async-hid` (форк 0.5.3) — все в `[target.'cfg(windows)']`,
  не ломают Linux-сборку.

## Выводы

1. Волна чистая по секретам и по юнит-тестам; clippy/тесты зелёные.
2. H1 (обогащение при `source == "agent"`) — единственное место, где стоит
   провести проверку перед релизом 0.1.
3. M1/M2 — техдолг, зафиксирован в отчёте самой MSI-волны; в этой волне
   новая работа не требуется.