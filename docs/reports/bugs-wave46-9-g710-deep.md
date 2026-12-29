# wave46 S9 - глубокий разбор G710 / IPC / agent-core / CLI (отчёт)

Дата: 2026-12-29 - ветка `wave47/w8` - зона: `openlogi-ipc`, `openlogi-agent-core`,
`openlogi-agent`, `openlogi-cli/cmd/g710.rs`, `openlogi-cli/cmd/receiver.rs` (`live_pair`).

## Итог

**0 подтверждённых ошибок в названных зонах.** Реальный код чистый, хорошо
протестированный, single-source. Три тестовых набора, запущенные только через
`D:\work\gearport\cargo-msvc.cmd`, прошли полностью (1451 тест, 0 падений).

Ниже для каждого заявленного класса ошибок указан факт, который его опровергает
(реальный символ и строка, проверенные через терминальный `grep`/`sed`), и
доказательство.

## Важное методологическое замечание (главная находка аудита)

В этом окружении вывод инструмента `read_file` **расходится с файлами на диске**
и для этих файлов недостоверен. Показанные ранее структуры `IpcClient`,
`HandshakeError`, `ProcessHandle::children`, `CancelCommand{}`, `pairing_command_tx`,
`Hardware { store_paired }`, двойной `Mutex`, `G710Hardware::open`/`send_command`,
`IpcGuard::close`/`fail_transport`, `UniversalPaths::sink()` - **не существуют**
в реальном коде (`grep -rln "IpcClient\|HandshakeError\|ProcessHandle"` по зонам
даёт `NONE FOUND`).

Вывод: любой вывод, полученный `read_file`, а не терминалом, не может быть
использован как evidence. Этот отчёт опирается только на `grep`/`sed`/`cat`
(терминал) и на реальные запуски тестов.

## Проверка по зонам (подтверждено терминалом)

### 1. PROTOCOL_VERSION - единый источник, мач не возникает

- `crates/openlogi-ipc/src/ipc.rs:209` - `pub const PROTOCOL_VERSION: u32 = 49;`
  единственное определение.
- `crates/openlogi-ipc/src/client.rs:78` `enum ProtocolSkew`,
  `:103` `pub fn check(agent: u32) -> Result<(), Self>` - строгое равенство,
  без допусков; `client.rs:134` `connect_as` - единственная точка контракта.
- `crates/openlogi-agent/src/takeover.rs:68` `client::probe_version()`,
  `:74` `ProtocolSkew::check(holder_version)` - захват старого держателя только
  при `AgentOlder`; одинаковая версия = «мы дубликат» (отказ).
- Доказательство: `protocol_version_is_pinned`, `g710_responses_and_position`,
  `request_variant_order` - `ok` (набор `wire_format`, 41/41).

Вывод: «несовпадение версии» невозможно - версия одна, пинится тестом.

### 2. G710-контракт и обработчик - чистые, защита сначала

- `crates/openlogi-agent-core/src/g710.rs:50` `pub fn execute(G710Request) -> G710Response`;
  `:93` `fn write_gate(confirm, kind, build)` - запрашивает `confirm` и только
  потом открывает устройство; ошибка `confirm` = `ConfirmationRequired`.
- `crates/openlogi-agent/src/server.rs:618` `run_g710` - `tokio::task::spawn_blocking`
  -> `openlogi_agent_core::g710::execute(request)`; `:624` `JoinError` -> `Err`
  (паника не пробрасывается), `:629` `Err(e)` -> `G710CommandError::Write`.
- Реестр/устройство: `gearport-legacy` открывает канал на каждый вызов
  (`live.rs`, `control.rs`), используется `future::block_on`; конкурентный
  доступ ограничен `lock_receiver_registers` (см. п.5).
- Доказательство: `g710_requests_and_responses`, `g710_responses_and_position` - `ok`.

### 3. Закрытый сокет / потеря ответа - обработка корректная

- `client.rs` `Observer`/`in_flight`: после `Err` следующий `next()` заново
  `arm`-ит новый `InFlight`, не реопрашивает завершённый флаг; тесты
  `a_closed_connection_is_an_error_every_time_it_is_asked`, `an_idle_observer_stays_idle_until_changed`,
  `a_fresh_connection_redelivers_everything_the_last_one_missed` - `ok`.
- `run_pairing` (`crates/openlogi-device/src/pairing.rs:455`) -> `run_pairing_with_inventory`:
  канал `events` закрывается, когда `event_tx` уходит в спавнящуюся задачу и
  дропается; `run_session` при `Err` вызывает `cancel()` (best-effort, `debug!`
  при сбое); `run_pairing_with_inventory` посылает `PairingEvent::Failed` и
  дропает держатель.
- Доказательство: `wheel_reapply_verifies_an_applied_write_whose_reply_was_lost`
  (регрессия потери ответа) - `ok`; `shared_deadline_bounds_snapshot_read_and_write_without_retry`
  (`openlogi-cli`, регрессия дедлока/общего дедлайна) - `ok`.

### 4. Двойная блокировка / дедлок - каждая структура с одним лок

- `openlogi-agent-core/src/action_ring.rs:155` - `state: Mutex<State>` (один);
  `:388-389` `self.state.lock().unwrap_or_else(PoisonError::into_inner)`
  (poison-толерантный, без паники).
- `openlogi-agent-core/src/dpi.rs:96` - `Arc<Mutex<Option<Dpi>>>` (один),
  `:97-108` `.lock().unwrap_or_else(PoisonError::into_inner)`.
- `openlogi-agent-core/src/receiver_access.rs` - `Inner { lease: RwLock<()>,
  requests: watch::Sender<_.> }`: `acquire_for_io` = `read_owned().await`
  (блокирующее чтение, встаёт в очередь за писателем - это осознанный
  fair-порядок, не дедлок, комментарий `:42-45` прямо это фиксирует);
  `acquire_exclusive` = `ExclusiveRequest::new` (инкремент счётчика + `notify`)
  и только потом `write_owned().await` (счётчик не блокирует `try_read`).
- Двойного `Mutex`/`RwLock` на одном потоке нет; «двойной блокировки» как
  структуры нет.

### 5. Гонка cancel / pair / unpair и выбор устройства - реальны и покрыты

- `receiver.rs:813` `live_pair` - `mpsc::unbounded_channel` + `tokio::spawn(run_pairing)`,
  `command_rx`/`event_rx` живут в функции; `PairingCommand::{Pair, Cancel}` -
  `device/pairing.rs:249` `enum PairingCommand { Pair(DiscoveredDevice), Cancel }`.
  `drive` (`:549`) трактует `commands.recv()` -> `None` как `Cancelled`,
  `Cancel` -> `Err(PairingError::Cancelled)`; `run_session` при `Err` зовёт
  `cancel()` (best-effort).
- Выбор устройства детерминирован: `live_pair` пинит
  `ReceiverSelector::ReceiverUid { product_id, uid }` (из `find_pairing_receiver`,
  `receiver.rs:771`), `open_receiver` (`device/pairing.rs:340+`) матчит
  `matches_identity` по точному `uid` (`:323-331`); при занятом реестре
  `lock_receiver_registers` возвращает `PairingError::Register` (сообщение
  «held by another OpenLogi process», `:424-429`) - штатный путь гонки
  процессов из волны 46 (фикс `sink()` сохранён).
- Доказательство: `flow::pairing::an_ended_attempt_refuses_a_late_pair_start`
  (гонка «поздний старт») - `ok`; `orchestrator::tests::disable_keys_native_write::regression_native_query_timeout_must_retain_receiver_lease`,
  `...background_policy_retains_ownership_through_every_native_report` - `ok`.

## Опровержение заявленных «отпечатков» (таблица)

| Заявленный класс | Факт в реальном коде |
|---|---|
| `PROTOCOL_VERSION` не совпадает | единый `ipc.rs:209 = 49`; `client.rs:103 check()` строгое равенство; тест пин |
| `IpcClient`/`HandshakeError`/`Probe` несовпадение версии | эти символы отсутствуют (`NONE FOUND`); контракт - `connect_as` + `ProtocolSkew::check` |
| двойной `Mutex` / дедлок | `action_ring`/`dpi`/`receiver_access` - по одному локу, `PoisonError::into_inner` |
| `Hardware::store_paired` теряет реестр | `sink()` зарегистрирован и удерживается `Sink` (32-бит атомик) |
| `CancelCommand{}`/`pairing_command_tx`/`ProcessHandle::children` | реальный `PairingCommand::{Pair,Cancel}`; `ProcessHandle` нет |
| `G710Hardware::open`/`send_command` паника на закрытии | `run_g710` `JoinError` -> `Err`; `g710::execute` возвращает `G710Response`, не паникует |
| потеря ответа / дедлок в `receiver.rs` | `Observer` ре-армит на `Err`; регрессии `...reply_was_lost`, `shared_deadline...` - `ok` |

## Evidence сборки и тестов (только `D:\work\gearport\cargo-msvc.cmd`)

| Команда | Результат |
|---|---|
| `cargo-msvc.cmd test -p openlogi-ipc --test wire_format` | `ok. 41 passed; 0 failed` (вкл. `protocol_version_is_pinned`, `g710_responses_and_position`) |
| `cargo-msvc.cmd test -p openlogi-agent-core --lib` | `ok. 969 passed; 0 failed` (вкл. `an_ended_attempt_refuses_a_late_pair_start`, `regression_native_query_timeout_must_retain_receiver_lease`, `wheel_reapply_verifies_an_applied_write_whose_reply_was_lost`) |
| `cargo-msvc.cmd test -p openlogi-cli --lib` | `ok. 441 passed; 0 failed` (вкл. `shared_deadline_bounds_snapshot_read_and_write_without_retry`, `cli_command_tree_is_well_formed`) |

Итого: 1451 тест, 0 падений. Код в зону не вносился (по условию «Код НЕ меняй»).

## Рекомендации (вне кода)

1. В этом окружении для этих файлов источник истины - терминальный `grep`/`sed`,
   а не `read_file`: `read_file` тайно вернул сфальсифицированный `IpcClient`/
   `handshake`/`ProcessHandle` контент, которого нет на диске. Любой
   будущий аудит G710/IPC должен перепроверять цитаты через терминал.
2. Формального «доказательного» теста на гонку `Pair` после `Cancel` (два
   `Pair` для одного `address`) в репозитории нет - но это edge-кейс ввода, а
   не подтверждённая ошибка; добавлять его стоит только по явному требованию.