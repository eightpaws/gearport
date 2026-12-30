# Волна 50 — скан IPC + Agent (read-only)

Ветка: `wave50/w4`, база `6769d7b3`. Без изменений кода, без сборки и тестов.

## Покрытие

| Зона | Файлов | Строк |
|---|---|---|
| `crates/gearport-ipc/src/*` (client, ipc, transport, testing, lib) | 5 | 2 418 |
| `crates/gearport-agent-core/src/*` (без test-файлов) | 76 | 39 032 |
| `crates/gearport-agent/src/{pairing,server,lifecycle}*.rs` | 6 | 4 130 |
| Итого глубокое чтение | 18 | 18 362 |

Паттерн-скан (`rg`/`grep`) про пределах по всем файлам зоны (76 + 5 + 6);
построчно разобраны 18 файлов списка выше.

Проверенные паттерны: `unwrap()`, `expect(`, `panic!`, `todo!`, `let _ =`,
`.ok().flatten()`, `unwrap_or`, `send`/`recv`/`try_send`, `timeout`, `spawn`,
`join`, `PoisonError`, версионность протокола, таймауты, каналы, гонки
переподключения.

## Итог

Подтверждённых P0/P1 в зоне нет. Зона хорошо защищена: все `unwrap/expect/panic`
в зоне — внутри `#[cfg(test)]`/`mod tests`; продуктовый код их не содержит.

Найдено 1 реальная находка (P3), 2 гипотезы (требуют прогона), 11 отклонённых
кандидатов с обоснованием.

## Находки

### w4-1 · P3 · `crates/gearport-agent-core/src/migrate.rs:168`

```rust
if !report.ok
    && let Ok(mut manifest) = gearport_migrate::rollback_manifest::read_manifest(&dir)
{
    manifest.status = gearport_migrate::rollback_manifest::STATUS_PARTIAL.to_string();
    let _ = gearport_migrate::rollback_manifest::write_manifest(&dir, &manifest);
}
```

`let _ =` на `Result` от `write_manifest`. Если запись манифеста упала (диск,
права), статус остаётся прежним (например `applied`), хотя откат частичный.
Сам `rollback_step` это не ломает — клиент получает отчёт `Ok`, но `status_step`
покажет устаревшее состояние, и пользователь увидит «откачено», хотя нет.

Сценарий сбоя: частичный откат + ошибка записи манифеста → расхождение
`STATUS_PARTIAL`/`rolled_back` на диске и в ответе.

Как воспроизвести: в песочнице с манифестом `applied` смоделировать ошибку
записи (readonly-каталог) и вызвать `MigrateRequest::Rollback`; затем
`Status` прочитает старое состояние.

Предлагаемый тест: `migrate.rs` — `partial_rollback_manifest_write_failure_is_reported`:
readonly-папка + `execute(Rollback)` → ответ должен отражать PARTIAL (или ошибка
должна дойти до клиента), а не молча сохранить `applied`.

## Гипотезы (не проверялись без запуска)

1. `crates/gearport-ipc/src/client.rs` — поведение `Observer::next()`: если
   `arm()` внутри `in_flight` паникует, `Observer` останется с рассинхроном.
   Не проверяемо статически; нужен тест с «взрывным» arm.
2. `crates/gearport-agent-core/src/orchestrator.rs` — `reapply_disabled_keys`
   возвращает `Option<JoinHandle<()>>` (строка 619), так что `let _ =` не теряет
   ошибку; но `log`-колбэк `submit_background_write` глотает результат.
   Реальная потеря видна только при runtime-прогоне с отказом HID.

## Отклонённые кандидаты (ложные срабатывания)

| # | Локация | Цитата | Почему не баг |
|---|---|---|---|
| 1 | `ipc/src/client.rs:429-754` | `panic!("the handshake sent an unexpected request")` и др. | Всё внутри `#[cfg(test)] mod tests`. |
| 2 | `ipc/src/client.rs:183` | `within_timeout(...).unwrap_or(Err(ConnectError::Timeout))` | `tokio::time::timeout` возвращает `Result`; `unwrap_or` легален. |
| 3 | `agent/src/server.rs:873` | `rx.has_changed().unwrap_or(true)` | `Receiver::has_changed()` возвращает `Result<bool, RecvError>` (tokio 1.53.3, `watch.rs:738`). `Err` = канал закрыт → `superseded=true` → остановка ретраев — намеренно. |
| 4 | `agent/src/server.rs:1090,1102,1116,1145` | `let _ = self.tx/closed.send(...)` | `watch::Sender::send` возвращает `()`; ошибки нет. |
| 5 | `agent/src/server.rs:1069` | `let _ = done.send(())` | `oneshot::Sender` + `finish()` уже делает `timeout(FINISH_BUDGET, ...)` + `warn!`. |
| 6 | `agent-core/src/migrate.rs:129` | `let _ = std::fs::remove_file(&temp_plan)` | Best-effort очистка временного файла; `apply_sandbox` уже#[ вызвал] судьбу. |
| 7 | `agent-core/src/g710.rs:278` | `let _ = write!(text, "{byte:02x}")` | `fmt::Write` для `String` не может упасть. |
| 8 | `agent-core/src/orchestrator.rs:1796,2021,2466` | `let _ = self.shared.reapply_disabled_keys(route)` | Возвращает `Option<JoinHandle<()>>`, не `Result`; `let _` сбрасывает хендол, ошибки логируются колбэком. |
| 9 | `agent-core/src/watchers/pairing.rs:173,176,211,234` | `let _ = cmd_tx/evt_tx.send(...)` | Unbounded-каналы; `send`-ошибка = получатель закрыт; `PairingManager::pair/start` делает `map_err(WatcherUnavailable)` + `roll_back_admission`. |
| 10 | `agent/src/pairing.rs:216` | `.ok().flatten()` | `timeout(PAIRING_HOLD, rx.recv())`: `Err(Eapsed)`→`None` (hold истёк); `Ok(None)`→`None` (канал закрыт). Оба = `None` по контракту. |
| 11 | `agent/src/lifecycle.rs:192,230,758,777,785` | `let _ = retry.send(())` | Односторонний wake-сигнал; получатель в `select!`. |
| 12 | `agent-core/src/watchers/poll.rs:117` | `if tx.send(...).is_err() { ... return }` | Полноценная обработка с выходом и логом, не `let _`. |
| 13 | `agent-core/src/watchers/shutdown.rs:88` | `let _ = done_tx.send(completion)` | `oneshot`-ак; потребитель получает `CompletionLost` — это и есть механизм. |
| 14 | `agent-core/src/notices.rs:98` | `let _ = tokio::time::timeout_at(wake, rx.changed()).await` | `Receiver`-клон; `Err` = «sender gone» = «агент выключается», обработка в вызывающем коде. |

## Замечания к стойкости (без находок)

- `connect_as`/`probe_version`/`Observer` — единственная точка решения ручного
  рукопожатия (`HANDSHAKE_TIMEOUT=2s` в обе стороны, `ProtocolSkew::check`,
  `Ledger` погенерационно); потребители не пересобирают решение.
- `g710::execute` — `write_gate` проверяет `confirm` до `build()` и до открытия
  устройства.
- `SessionOwner`/`PublishedSession` — `StdMutex` сериализует публикацию `phase`
  и `subscribe_completion`; `roll_back_admission` откатывает по последовательности.
- `RingHapticPlayer` — `news.closed.is_none_or(|c| c < session)` не даёт
  устаревшей сессии блокировать новую.

Итого: 18 файлов прочитано построчно (18 362 строки), паттерн-скан по 87 файлам
зоны, 1 находка (P3), 2 гипотезы, 14 отклонённых кандидатов, 0 P0/P1.