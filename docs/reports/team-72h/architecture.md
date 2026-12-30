# Gearport 0.1.x: архитектурный обзор (72 часа)

Дата: 29.12.2026. Ветка: `wave53/w2`, HEAD `47a72c34`. Роль: архитектор.
Вход: `docs/GEARPORT-CODE-MAP.md` (v7), `AGENTS.md` + `AGENTS.md` каждого
крейта, корневой `Cargo.toml`, `release-plz.toml`, `packaging/windows/Gearport.wxs`,
код ключевых крейтов (перечень в разделе 6), `docs/specs/*` (контракты),
план `plan-72h-0.1.x.md`.
Ограничения задачи: код не менялся, сборка не запускалась, отчет - только
статический анализ дерева на `47a72c34`.

## 0. Главная мысль

Архитектура для 0.1.x готова на большую часть. Три процесса (GUI, агент,
оверлей), append-only IPC-контракт (v49), типизированные ошибки, агент как
единственный владелец HID, песочница и журнал отката для импорта - все это
уже есть и проверено тестами (сводка волн 8-19: 3072 из 3073 имен прогонов
зеленые). Остаток 0.1.x - это в основном продуктовые задачи, не
архитектурные:

1. G710+ - живая запись и IPC уже есть, нет только GUI-панели.
2. Импорт - есть до песочницы; "рабочий конфиг" требует одного явного шага
   (коммит из песочницы в реальную конфигурацию), которого намеренно нет.
3. Отключение вендоров - ядро (`gearport-guard`) и CLI есть, нет IPC и GUI,
   и нужно решение по правам администратора.
4. Версия 0.1.0 - конфликтует с MSI 0.9.2 по MajorUpgrade; нужно решение
   по упаковке до релиза.
5. Инструментария производительности (`GEARPORT_PERF`) в коде нет.

Ниже - факты, риски и конкретные задачи.

## 1. Текущая архитектура: факты из кода

### 1.1 Процессы и границы крейтов

- Три процесса в установке: `gearport-desktop` (GPUI, чистый IPC-клиент),
  `gearport-agent` (весь HID/ввод), `gearport-overlay` (сестра GUI, линкует
  `gearport-ui`, не `gearport-desktop`). CLI - диагностическое исключение:
  `gearport list` читает снапшот агента, диагностические подкоманды ходят
  в железо напрямую.
- Слой типов: `gearport-core` (конфиг TOML, `SCHEMA_VERSION = 11`, `brand`,
  `paths`, `DeviceRoute`, биндинги; без I/O), `gearport-hidpp` (хард форк,
  60+ фич, не трогать), `gearport-device` (сессии, запись, pairing,
  `slots.rs`), `gearport-hid` (транспорт этой машины), `gearport-agent-core`
  (оркестратор, watchers, `migrate.rs`, `g710.rs`), `gearport-ipc`
  (контракт), `gearport-desktop` (состояние + UI).
- Граница "GUI не трогает устройство" прописана в
  `crates/gearport-desktop/AGENTS.md` и подкреплена в
  `crates/gearport-ipc/AGENTS.md` астарграп-гардами (`ipc-*.yml`):
  клиенты не сравнивают `PROTOCOL_VERSION`, не вызывают `declare_client`,
  `observe` или `declare` вне `client.rs`.
- Четыре несоизмеримых словаря "kind" (Bolt-регистр, фича `0x0005`,
  строка реестра ассетов, `DeviceKind`) - конвертировать только на границе,
  по сырым значениям не пересекать (правило `gearport-device/AGENTS.md`).

### 1.2 IPC-протокол

- `crates/gearport-ipc/src/ipc.rs`: `PROTOCOL_VERSION = 49`, история
  `v2..v49` в док-комментарии (одна строка на релиз). `#[tarpc::service]
  trait Agent` - порядок методов держать обязательно (bincode кодирует
  индекс варианта); `protocol_version` - метод 0 навсегда.
- Транспорт: `interprocess` (named pipe на Windows, unix-socket на Unix),
  `tarpc` + `serde_transport` + `Bincode::default()`; `endpoint_name()` в
  `transport.rs`. На Windows работает через пропатченный `mio` (git-ревизия
  в `[patch.crates-io]`) - стопгап до релиза `mio` с фиксом; не удалять.
- Состояние доставки: `Agent::observe(since) -> Observation` -
  level-триггерный канал полного состояния, не дельта; `OBSERVE_HOLD`
  (20 секунд) служит heartbeat'ом; `Observer` в `client.rs` держит
  поколение соединения и один `observe` в полете; `ConnectionOwner` в
  `gearport-desktop/src/services/ipc/link.rs` отбрасывает ответы
  устаревшего поколения. Подписки/реплей не нужны - клиент сходится с
  одного вызова.
- Рутина CLI/агента: `connect_as(kind)` - хендшейк и суждение о версии
  внутри `HANDSHAKE_TIMEOUT`; `probe_version` - только у хендшейка
  takeover'а. `ClientKind::{Gui, Cli, Overlay}` - macOS-гейт пробуждения.
- Золотые тесты: `crates/gearport-ipc/tests/wire_format.rs` - изменение
  любого wire-типа требует регенерации и `PROTOCOL_VERSION` выше
  последней релизной версии.

### 1.3 Модель ошибок

- Типизированные домены на проводе: `WriteError` (включая `DpiNotApplied`,
  `HostSlotEmpty`, `BacklightNotApplied`...), `PairingFailure`,
  `PairingCommandError`, `ActionRingCommandError`, `G710CommandError`
  (`ConfirmationRequired`, `Device`, `Unsupported`, `Encoding`, `Write`),
  `ConfigReloadError`, `SavedConfigVerdict` (своя ревизия принята / правка
  извне).
- Слабое место модели: `MigrateResponse { ok, exit_code, json, error }` и
  `G710Response { ok, json, error }` - строковый JSON-контракт. Для
  мастера импорта это приемлемо (версия схемы `kind` + `schema_version`
  внутри),
  но новые панели обязаны разбирать JSON по схеме `agent-core::g710`
  (`G710_JSON_SCHEMA_VERSION = 1`) и не выдумывать своих кодов:
  контракты живут в `docs/specs/migrate-contract.md` §7 (коды 0/2/4/5/6)
  и `g710-protocol.md`.

### 1.4 Безопасность мутаций

- Агент - единственный владелец выходных каналов: GUI не открывает
  ресивер/устройство (контракт + комментарий к `start_pairing` в `ipc.rs`).
- G710+: `G710Request::* { confirm }`; `gearport-agent-core/src/g710.rs::
  write_gate` - отказ до открытия устройства, если `confirm == false`.
  Запись идет через `gearport_legacy::apply_live` (пред-снимок,
  верификация чтением, откат переписыванием; `run_session` - чистая
  функция, покрыта тестами на моках).
- Ресивер: `gearport-agent-core/src/receiver_access.rs` - RW-аренды
  (чтение - шаринг, пейринг и переход хоста - эксклюзив).
- Импорт: песочница (`gearport-migrate::sandbox`) - отказ писать в
  реальные конфиг-каталоги, проверка симлинк-побега до записи,
  `rollback_manifest` (`.gearport/manifest.json`, `sha256`, `was_absent`,
  идемпотентен).
- Вендоры: `gearport-guard` - политика реестра как данные;
  `policy::blocked_ids` отклоняет HWID вендора Logitech на входе (жесткая
  граница §5 спеки); `Journal` + `rollback_journal` - откат
  EXACT-значений. Реестр пишет только `WindowsRegistryBackend`; в крейте
  нет чтения реального реестра - все живые записи через CLI
  (`crates/gearport-cli/src/cmd/guard.rs`: `deny/apply/rollback/status`,
  `require_live_registry`, `--yes`-гейт).
- Приватность: `SerialPolicy`-маска в `devices --json` (имена микрофонов
  под `Suppress`/`Redact`), "no secrets by construction" в отчетах
  миграции.

### 1.5 Состояние и владение

- Агент: `Orchestrator` + `SharedHandles`
  (`gearport-agent-core/src/orchestrator.rs`, ~2200 строк): устройства,
  watchers (inventory, gesture, keyboard, light, pairing, key_display),
  `ActionRingSession`, `ObservableState`.
- Desktop: `AppState` (`state.rs` 720 строк + 30+ модулей `state/*.rs`,
  суммарно ~14 тыс. строк) с подписками на изменения; все изменения -
  только из `Runtime::on_agent_update` (единственный потребитель
  `observe`). Временные данные (hover, поповер) - у владельца компонента.
- Конфиг: `gearport-core::config` (TOML, `SCHEMA_VERSION = 11`, миграции
  `config/migrate.rs`), `pick_config_path` - старый конфиг читается,
  новый пишется только при первом сохранении; `ConfigRevision` - источник
  истины о том, чье сохранение последнее.
- G710+: `G710Session` (`gearport-legacy/src/session.rs`) поверх
  `SimulatedDevice` для тестов; живой Windows-канал - `control.rs`
  (`ControlChannel`, `imp` поверх `async-hid`, FFI нет - хендл
  принадлежит `async-hid`, закрывается на drop).

### 1.6 Async и потоки

- Агент: `tokio`-рантайм; `run_migrate`/`run_g710` в `server.rs` уходят в
  `tokio::task::spawn_blocking` - блокирующее железо не держит
  IPC-реактор. `RingHapticPlayer` - максимум одна волна в полете,
  побеждает последняя (иначе попутные таймауты на канале ресивера).
- Desktop: `runtime.rs` - один `tokio::select!`-луп: обновления агента,
  загрузка `AssetResolver`, скан камер, команды ассетов; скан камер на
  `background_executor` (GPUI-экзекьютор, не `tokio::time`), следующий
  тик только после срабатывания. IPC-клиентский поток шлет апдейты в
  `mpsc`; закрытие канала -> `AgentLink::Unreachable` (не вечный спиннер).
- Память: `observe()` отдает полное состояние при каждом изменении -
  объем на тик ограничен инвентарей + `ForegroundApps` + `lights` + `flow`
  (`FlowStatus` намеренно без пинг-последовательностей).

### 1.7 Мёртвый код, дубли, длящееся

- `next_pairing`/`next_action_ring` в `ipc.rs` - намеренно оставлены
  (порядок методов - wire-формат), не удалять.
- `slots.rs` - на волне 13 был API без потребителей; с волн 17-18
  потребители есть (`receiver slots`, `pair|unpair --dry-run`). Дубль
  `PAIRING_SUB_REGISTER_BASE` уже устранен (единый владелец -
  `pairing/requests.rs`).
- `driver_id: "g710-legacy"` не зарегистрирован в
  `gearport-device-registry` (находка E7 волны 14); каталогизация G710+
  в GUI идет по имени/ключу (`app/home/unified.rs::is_g710_record`) -
  рабочий обход, но не источник истины.
- Единственное падение тестов - `app::tests::corpus::contributed_corpus_
  projects_identity_...` в desktop (945/946), воспроизводится на чистом
  `HEAD`, не волновое; чинится отдельно.
- `GEARPORT_PERF`/`GEARPORT_PERF` - в коде не найдено ни одного вхождения:
  инструментирования из плана 0.1.x нет (см. раздел 4, задача A2).

## 2. Достаточность компонентов для целей 0.1.x

| Задача 0.1.x | Что уже есть (файлы) | Чего нет | Куда добавлять |
|---|---|---|---|
| Своя версия 0.1.0 и бренд | `brand.rs` (`APP_ID = org.gearport.gearport`), `updater.rs` (дефолт `eightpaws/gearport`), `packaging/windows/Gearport.wxs` (`Package Name="Gearport"`), бинарь `gearport` в `gearport-cli` | `REPO_URL`/`HELP_URL`/`RELEASES_URL` в `brand.rs` = AprilNEA; `AGENT_ID = org.gearport.agent`; корневой `Cargo.toml` `repository`/`authors`/`version = 0.9.2`; иконки `design/icon/gearport.*`, `gearport.ico`, `AppIcon.icns`, `tray-icon*.png` | `brand.rs`, `Cargo.toml`, `xtask/src/icon.rs`, `packaging/*`, `design/icon/gearport/` |
| G710+ живая запись | `gearport-legacy` (decode/encode/writer dry-run, `G710Session`, `control.rs` - Windows `imp` поверх `async-hid`, `apply_live` с пред-снимком/верификацией/откатом), IPC v49 `run_g710` + `G710Request {Status, Backup, Leds, Backlight, GameMode, Profile, Remap}` + `write_gate(confirm)`, `agent-core/src/g710.rs` (JSON-отчеты, схема v1), CLI `cmd/g710` с `--yes`-гейтом | GUI-панель G710+ (в `features/` нет); USBPcap-подтверждение страниц `[hypothesis]`; `driver_id: "g710-legacy"` в реестре | `crates/gearport-desktop/src/features/g710/` + `state/g710.rs` через `run_g710`; фикстуры `fixtures/raw-hid/g710-*`; спека `g710-protocol.md` §7 |
| Живой импорт G HUB/LGS | `gearport-migrate` (detect/plan/backup/convert/lgs_plan/sandbox/rollback_manifest), IPC v48 `run_migrate`, `windows/import_wizard.rs` (1573 строк, редактируемый план, все шаги в агенте), `convert` -> TOML `schema_version = 11` | Путь из песочницы в рабочую конфигурацию: `apply` намеренно только песочница; нет шага "записать проверенный план в `~/.config/gearport` + `reload_saved_config`" | Новый вариант `MigrateRequest::Commit { sandbox, force }` (в конец enum) + `agent-core::migrate::commit` (копия в `APP_DIR`/`pick_config_path`, атомарная запись, бэкап старого, `reload_saved_config`); шаг в `import_wizard.rs` |
| Отключение/возврат G HUB/LGS | `gearport-guard` (политика, `WindowsRegistryBackend`, `Journal`, `rollback`), `cli/src/cmd/guard.rs` (`deny/apply/rollback/status`, `require_live_registry`), `tools/vendor_autostart_audit.py` (read-only аудит, `--plan`), спека `vendor-autoinstall-block.md` | IPC-метод и GUI (сегодня только CLI с прямым реестром); остановка процессов/служб `LGHUBUpdaterService` и т.п. (в guard - только реестровые политики); решение по правам админа (UAC) | IPC `GuardRequest` (в конец сервиса) + `agent-core`-обертка `gearport-guard` + `windows/guard.rs` (диалог, журнал, откат); остановка процессов - отдельный модуль, `--dry-run` по умолчанию |
| Ресиверы (слоты, сопряжение, отвязка) | `pairing/requests.rs` (единый владелец байтов `ReceiverRequest` Bolt/Unifying, `slot_read`), `slots.rs`, `receiver_access.rs` (аренды), IPC `start_pairing`/`pair_device`/`cancel_pairing`/`unpair_device` (живые, в агенте), `windows/settings/receivers.rs` + `windows/add_device.rs`, CLI `receiver slots` + `pair|unpair --dry-run` | "Освобождение зависшего слота" (залипший слот, снятие блокировки) как выделенный сценарий; живые `pair`/`unpair` в CLI не реализованы намеренно (волна 18) | `gearport-device/src/pairing/` + CLI-сценарий `receiver heal`; в GUI - состояние `state/receivers.rs` + кнопка "очистить слот" |
| Производительность/RAM | `observe` (20 s hold, полное состояние), `OBSERVE_HOLD`, перенос блокирующих задач в `spawn_blocking`, скан камер на `background_executor`, `RingHapticPlayer` (максимум одна волна в полете, побеждает последняя) | Инструментарий (`GEARPORT_PERF`), замеры на ПК владельца, профилирование холодного/теплого старта, аудит RAM (`state/*` ~14 тыс. строк, дубли инвентаря) | Новый модуль `gearport-core::perf` (env-gated `tracing`-сены: этапы старта, IPC-раунд, первый кадр), хуки в `desktop/main.rs`, `desktop/runtime.rs`, `agent/main.rs`; замеры - `scripts/perf-smoke.ps1` |
| Автообновление | `platform/updater.rs` (GitHub-фид, `eightpaws/gearport` по дефолту), `release-plz.toml` (единый `version_group`), `release.yml` (владельцем релизов), MSI `MajorUpgrade AllowSameVersionUpgrades="yes"` | Версия `0.9.2 -> 0.1.0`: MSI-версия ниже установленной - риск `DowngradeErrorMessage` (см. риск R1) | Решение по упаковке (R1); коды не менять |

Вывод по достаточности: переиспользовать - весь стенд `pairing/requests`,
`receiver_access`, `gearport-legacy` (включая `control`/`live`),
`gearport-migrate`, `run_migrate`/`run_g710` (в том числе JSON-отчеты),
`mock_agent` (для потоков без железа), фикстуры `fixtures/raw-hid`,
модель `Observation` для доставки состояния. Добавить - G710+ панель
(desktop), `Commit` в импорт (агент), `GuardRequest` в IPC (агент+GUI),
`perf`-модуль (core), решение по упаковке MSI (R1).

## 3. Архитектурные риски 72 часов

R1. Версия 0.1.0 против MSI 0.9.2. Windows Installer сравнивает
`ProductVersion`: установка "0.1.0" поверх "0.9.2" выглядит даунгрейдом,
а `Gearport.wxs` объявлен `MajorUpgrade AllowSameVersionUpgrades="yes"` с
`DowngradeErrorMessage`. Варианты: (a) внутренний MSI-номер `0.9.3` при
видимой версии 0.1.0 - быстро, но две правды в метаданных; (b) новый
`ProductCode` + `RemoveExistingProducts` - честно, но требует теста на
чистой ВМ; (c) явное предложение удалить 0.9.2 перед установкой - самый
простой, но чувствителен к UX. Решение нужно до блока A (релиз 0.1.0),
иначе автообновление 0.9.2 -> 0.1.0 встанет.

R2. G710+ и конкурентные хендлы. `ReceiverAccess` есть только для
ресивера; хендл G710+ (`gearport-legacy`) открывает каждый вызов
(`async-hid`), а CLI (`cmd/g710`) ходит в железо напрямую - два процесса
могут держать один и тот же интерфейс. На Windows интерливинг фич-репортов
между процессами - риск каскадных записей. Минимальное решение для 0.1.x:
в путь `ControlChannel` (или в `apply_live`-обертку агента + в
CLI-диагностику) поставить именованный мьютекс (один процесс на
устройство); либо задокументировать "CLI g710 - диагностика, не
одновременно с GUI" и протестировать. Дороже - общий lease-реестр в
агенте - не в 72 часа.

R3. "`apply` вне песочницы" - намеренное ограничение (`gearport-migrate`,
`docs/specs/migrate-contract.md`). Нужно явное решение (задача C1): как
живая машина получает рабочий конфиг. Вариант "коммит песочницы в
реальную конфигурацию через новый `MigrateRequest::Commit`" сохраняет
бэкап/откат и не ломает контракт песочницы. Без этого шага пункт 2 плана
("живой импорт в рабочий конфиг") не выполняется.

R4. Версионирование IPC. `PROTOCOL_VERSION = 49` - правило: одно
изменение на релиз. Для 0.1.x (например, `MigrateRequest::Commit` -
вероятно) нужна одна строка истории `v50` и регенерация `wire_format.rs`
одновременно с изменением типов; `SavedConfig`-пары и `SerialPolicy`
не трогать.

R5. Широкое расползание правок по волне 52/53. Карта v7 и правило
"изменения общего файла апстрима - с тестом и минимальным диффом" -
хранить. Зоны с наибольшим числом волн правок (риск регрессий):
`gearport-desktop/src/state/*` (30+ модулей, ~14 тыс. строк),
`gearport-device` (891 тест), `gearport-cli/cmd/devices.rs`
(`camera_audio` + `SerialPolicy` + `ReceiverSlots` - три контракта в
одном файле). Любая правка в них - только с красным тестом и отдельной
веткой на каждый файл/модуль.

R6. Производительность без замеров. Бюджеты (старт 3.0/1.5 s, отклик
100 ms, кадр < 200 ms, RAM 150/100/300 MB, CPU 1%, появление устройства
<= 1.5 s) нельзя подтвердить без `GEARPORT_PERF` и базлайна на ПК
владельца; без замеров цифры не принимать (правило плана, раздел 3).
Кодовое инструментирование - задача A2, до оптимизаций.

R7. Приватность/PII на границе отчета. `SerialPolicy` и маски в
`devices --json` - не ломать: имя микрофонного эндпоинта и серийник по
умолчанию не публикуются; новые панели (G710, ресивер) наследуют ту же
маску. Сертификаты/ключи - не в лог и не в отчет.

R8. Окружение без живого железа. На ПК владельца без `USBPcap`-капчура
страницы G710+ с пометкой `[hypothesis]` не подтверждаются; фолбэк из
плана (заморозить спорные функции, выпустить подтвержденный минимум) -
правильный архитектурный путь: не активировать запись, если байты не
подтверждены (`g710-protocol.md` §7).

## 4. Конкретные задачи для плана (файлы, порядок, потоки, часы)

Обозначения: P - поток qwen4 (`code-local`, `code-local2`, `code-cloud`,
`code-cloud2` + ревьюеры), Ч - оценка часов работы потока, D - критерий
готовности.

### A. Фундамент (блок A, 8-11 ч суммарно)

| # | Задача | Файлы | Потоки | Ч | Критерий готовности |
|---|---|---|---|---|---|
| A0 | Решение по упаковке 0.1.0 (R1): вариант + тест на чистой ВМ | `packaging/windows/Gearport.wxs`, `release-plz.toml` (версия) | Architect + владелец | 1-2 | 0.1.0 MSI ставится поверх 0.9.2 без даунгрейд-ошибки; "О программе" = 0.1.0 |
| A1 | Версия 0.1.0 + ссылки + `AGENT_ID` | `Cargo.toml`, `crates/gearport-core/src/brand.rs` (`REPO_URL`, `HELP_URL`, `RELEASES_URL`, `AGENT_ID`), `.desktop`-файл, `design/icon/*` | P: `code-local` | 2 | `grep -ri aprilnea crates/gearport-core` пусто; `gearport --version` = 0.1.0; ссылки - `eightpaws/gearport` |
| A2 | `GEARPORT_PERF`-инструментарий (R6) | новый `crates/gearport-core/src/perf.rs` (env-gated `tracing`-сены), хуки `gearport-desktop/src/main.rs`, `runtime.rs` (установка, IPC-коннект, первый `observe`, первый кадр), `gearport-agent/src/main.rs` (старт, сокет) | P: `code-cloud2` | 2-3 | `GEARPORT_PERF=1` пишет файл с этапами; по умолчанию - ноль издержек; замеры в `docs/reports/perf-0.1.x.md` (базлайн) |
| A3 | Иконки (план, раздел 4): мастер-SVG -> ICO/PNG/ICNS | `design/icon/gearport/`, `xtask/src/icon.rs`, пути сборки, `tray-icon*` | P: `code-local2` | 3 | `grep -ri gearport.ico` в сборке пусто; иконка в трее/exe/MSI/About |

### B. G710+ (блоки B/C, 10-13 ч)

| # | Задача | Файлы | Потоки | Ч | Критерий готовности |
|---|---|---|---|---|---|
| B1 | GUI-панель G710+: статус/бэкап + запись с `confirm` | `crates/gearport-desktop/src/features/g710/` (панель), `state/g710.rs` (подписка на `run_g710`), вызов `Agent::run_g710` через `services/ipc` (новый `RunG710`-алиас по образцу `RunMigrate`) | P: `code-local` (1-2) + ревьюер байтов | 4 | Панель открывается для 046d:c24d; `Status`/`Backup` без железа не падают (mock/фикстура); запись с `confirm=false` -> `ConfirmationRequired` |
| B2 | Живые байты: USBPcap-капчур + правка `[hypothesis]` по `g710-protocol.md` §7 | `fixtures/raw-hid/g710-*`, `gearport-legacy/src/{events,led,backlight,mapping,game_mode}.rs`, спека | P: `code-cloud` (3-4) + владелец (капчур, дневной блок) | 3-5 | После капчура - все страницы подтверждены или заморожены (план, раздел 8); тесты по фикстурам |
| B3 | `driver_id: "g710-legacy"` в реестре + каталогизация в `devices` (минимально) | `gearport-device-registry`, `gearport-core/src/binding` (при надобности) | P: `code-local2` | 1 | `gearport devices` печатит G710+ как клавиатуру; тест |
| B4 | CLI `g710` - единый владелец хендла (R2) | `crates/gearport-cli/src/cmd/g710.rs` (+ обертка `gearport-legacy`) | P: `code-cloud2` | 2 | CLI и GUI не держат хендл одновременно; тест на мьютекс |

### C. Импорт (блоки C/D, 6-8 ч)

| # | Задача | Файлы | Потоки | Ч | Критерий готовности |
|---|---|---|---|---|---|
| C1 | `MigrateRequest::Commit` в конец enum (v50 при необходимости) + `agent-core::migrate::commit` (копия в `pick_config_path`, атомарная запись, бэкап старого, `reload_saved_config`) | `crates/gearport-ipc/src/ipc.rs` (append + `/// v50`), `crates/gearport-agent-core/src/migrate.rs`, `crates/gearport-agent/src/server.rs`, `wire_format.rs` | P: `code-cloud` | 3-4 | Коммит поверх существующего бэкапит и перезагружает; ошибка - без полузаписи; `cargo test -p gearport-ipc --test wire_format` зеленый |
| C2 | Кнопка "Применить в Gearport" в окне импорта | `crates/gearport-desktop/src/windows/import_wizard.rs` (шаг `Commit`), `state` (прогресс) | P: `code-local2` | 2 | Владелец видит прогресс, бэкап и откат; после - профиль работает |
| C3 | Отмена/права/конфликт: чистка `convert` (находка M1 `clippy::unnecessary_to_owned`) + конфликты привязок под конкретный ПК | `gearport-migrate/src/convert.rs` | P: `review-*` | 1 | `convert` clippy чист; конфликт привязок виден в UI |

### D. Вендоры (блоки C/D, 7-9 ч)

| # | Задача | Файлы | Потоки | Ч | Критерий готовности |
|---|---|---|---|---|---|
| D1 | IPC `GuardRequest` (в конец `Agent`-сервиса) + `agent-core::guard` (обертка `gearport-guard` + `journal`) | `crates/gearport-ipc/src/ipc.rs` (append), `crates/gearport-agent-core/src/guard.rs`, `crates/gearport-agent/src/server.rs`, `wire_format.rs` | P: `code-local` | 2-3 | План/применение/откат из агента; отказ - без записи в реестр |
| D2 | GUI-окно "Отключить Logitech": перечисление каналов, `--dry-run` по умолчанию, журнал, откат | `crates/gearport-desktop/src/windows/` (новое окно) + `features/` (карточки с превью) | P: `code-local2` | 3-4 | Владелец отключает/возвращает G HUB с откатом; данные пользователя не удаляются |
| D3 | Остановка процессов/служб Logitech (отдельный модуль, не в guard) | `crates/gearport-cli` или расширение `gearport-guard::windows` (только Windows, `PowerShell`-команды с `--dry-run` + `--json`) | P: `code-cloud` | 2 | `LGHUBUpdaterService` и т.п. видны; остановка с журналом; тест на ВМ |

### E. Ресиверы и производительность 2 (блоки D/G, 5-6 ч)

| # | Задача | Файлы | Потоки | Ч | Критерий готовности |
|---|---|---|---|---|---|
| E1 | "Освобождение зависшего слота": `receiver heal` (снять блокировку, rescan, снимок слотов) | `gearport-device/src/pairing/`, `gearport-cli/src/cmd/receiver.rs` | P: `code-cloud` | 2 | Залипший слот чистится; тесты на моках; `--json` |
| E2 | Профилирование старта/RAM: дубли инвентаря, скрытия состояний | `gearport-desktop/src/state/{inventory,devices}.rs`, `runtime.rs`, `services/ipc/link.rs` | P: `review-*` + `code-local2` | 3 | Замеры до/после; перенос тяжелых операций с UI-потока |

### F. Волна 52/баги (блоки E/G, по остатку)

Сканы волн 50 (`wave50-scan-*.md`) - вход в очередь; правки P1/P2 -
только красные тесты + свежий ревью; долг `fmt`/`clippy` файлов волн
15-17 закрывается одним проходом `cargo fmt` + фикс `too_many_lines`/
`cast_possible_truncation` (волна 17: 93 блока `fmt`).

### Порядок зависимостей

1. A0 (версия/MSI) - блокер всего релизного конвейера.
2. A1/A2/A3 - параллельно, не пересекаясь по файлам.
3. B1/B4 - после A1 (брендинг); до живого капчура (B2) можно писать по
   фикстурам и `mock_agent`.
4. C1 -> C2 - после A0 (версия).
5. D1 -> D2 -> D3 - C-шаги импорта не мешают.
6. E1/E2 - после B (стабильный агент).
7. F - по остатку времени, всегда после гейта затронутых крейтов.

### Бюджет часов

Ключевые задачи A-E: 37-47 человеко-часов. При 8 потоках и дневных
простоях владельца это укладывается в 72 часа с запасом на ревью и
мертвые пути.

## 5. Что нельзя ломать в 0.1.x

- `gearport-hidpp` - хард форк, 60+ фич, свои правила в
  `crates/gearport-hidpp/AGENTS.md`.
- `pairing/requests.rs` - единый владелец байтов ресивера (Bolt `0xC0`/
  `0xC1`, Unifying `0xB2`); байты не собирать заново ни в CLI, ни в GUI.
- `receiver_access.rs` - аренды ресивера; не обходить эксклюзив.
- `Observation`/`Generation`/`Observer` - контракт доставки состояния;
  не добавлять подписки/дельты.
- `wire_format.rs` - золотые тесты; любое изменение wire-типа -
  регенерация + `PROTOCOL_VERSION` по правилу `gearport-ipc/AGENTS.md`.
- `SerialPolicy`-маски и приватные поля в `devices --json`.
- `blocked_ids` (HWID Logitech не входят в `DenyDeviceIDs`) - граница §5.
- `release-plz.toml` - не урезать; единая версия; теги - только
  release-plz/release.yml.
- `mock_agent` (`gearport-agent-mock`) - единый способ тестировать GUI
  без железа; не заменять на прямые вызовы.
- Контракт `gearport-migrate` (`migrate-contract.md`, коды 0/2/4/5/6) -
  песочница и `rollback_manifest` не обходятся.
- `[patch.crates-io] mio` - не удалять до релиза `mio` с фиксом.
- Правило карты: изменения общего файла апстрима - с тестом и
  минимальным диффом; новые вендоры - только `gearport-vendor-*`
  (после 0.1.x).

## 6. Использованные источники

- `docs/GEARPORT-CODE-MAP.md` (v7, срез волн 1-19).
- `AGENTS.md` (корень), `crates/gearport-ipc/AGENTS.md`,
  `crates/gearport-desktop/AGENTS.md`, `crates/gearport-device/AGENTS.md`,
  `xtask/AGENTS.md`.
- `Cargo.toml` (workspace: версия 0.9.2, `unsafe_code = deny`, lints,
  `mio`-патч, `default-members`).
- `release-plz.toml` (единый `version_group`, релиз-модель).
- `packaging/windows/Gearport.wxs` (`Package Name="Gearport"`,
  `MajorUpgrade AllowSameVersionUpgrades="yes"`).
- `crates/gearport-ipc/src/ipc.rs` v49 (`run_migrate`, `run_g710`,
  `G710Request`/`G710Response`, `MigrateRequest`/`MigrateResponse`),
  `client.rs` (`ConnectError::Skew`, `Observer`), `transport.rs`.
- `crates/gearport-agent-core/src/g710.rs` (схема отчетов v1,
  `write_gate`), `migrate.rs` (`execute`, дефолтные пути),
  `receiver_access.rs` (аренды), `orchestrator.rs` (`SharedHandles`).
- `crates/gearport-agent/src/server.rs` (делегирование `run_migrate`/
  `run_g710` в `spawn_blocking`), `takeover.rs`, `autostart.rs`
  (`HKCU\...\Run` на Windows), `bin/mock_agent.rs`.
- `crates/gearport-legacy/src/{lib,control,live,session,writer,encode}.rs`
  (`ControlChannel`, `imp`/`async-hid`, `run_session`, `G710Session`).
- `crates/gearport-guard/src/{lib,policy,apply,backend,journal}.rs`
  (граница §5).
- `crates/gearport-cli/src/cmd/{g710,guard,receiver}.rs` (гейты,
  `--dry-run`, `--json`).
- `crates/gearport-desktop/src/{runtime, state, services/ipc,
  windows/import_wizard}.rs` (select-луп, `AppState`, `ConnectionOwner`,
  `RunMigrate`, шаги мастера импорта).
- `crates/gearport-core/src/{brand,config,update_feed}.rs`
  (`SCHEMA_VERSION = 11`, `APP_ID`, `REPO_URL` - AprilNEA, требует A1).
- Спеки: `docs/specs/{migrate-contract,g710-protocol,g710-write-plan,
  g710-usbpcap-plan,receiver-slots,devinfo-contract,devinfo-extension,
  vendor-autoinstall-block,ui-inspector-plan}.md`.
- Отчеты волн 50 (`docs/reports/wave50-scan-*.md`, `wave50-triage.md`) -
  вход в очередь волны 52.