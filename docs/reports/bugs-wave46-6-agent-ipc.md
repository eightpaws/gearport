# Волна 46 (w6): поиск ошибок — gearport-agent-core, gearport-agent, gearport-ipc, gearport-cli (g710)

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w6`, ветка `wave46/w6`,
HEAD `eab7480b` (`docs: close 29.12 development stage`). Код не менялся;
отчёт только.

Инструментарий (Windows/MSVC): `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`,
`C:\Users\Greensneak\.cargo\bin\cargo`. Обёртка `D:\work\gearport\cargo-msvc.cmd`
в этом окружении не давала вывода (открывала консоль VsDevCmd и завершалась),
поэтому прогоны шли прямым вызовом cargo с теми же переменными.

## Метод

Статический разбор (полное чтение):

- `gearport-ipc`: `ipc.rs` (контракт, версии v2-v49, `G710Request`/
  `G710Response`/`G710CommandError`, `MigrateRequest/Response`), `client.rs`
  (хендшейк, `ConnectError`, `ProtocolSkew`, `Ledger`, `Observer`),
  `transport.rs` (Windows: именованный канал `gearport-agent.sock`),
  `testing.rs`, `tests/wire_format.rs`.
- `gearport-agent`: `server.rs` (все хендлеры, `run_g710`/`run_migrate`
  через `spawn_blocking`+oneshot), `main.rs`, `startup.rs` (гарды и
  окна сна), `lifecycle.rs`, `shutdown.rs`, `overlay.rs`
  (супервайзер), `pairing.rs`, `pairing/session.rs`, `takeover.rs`,
  `tray_model/tests.rs` (гипотеза о брендинговых строках).
- `gearport-agent-core`: `g710.rs` (гейт `confirm`, `leds_intent`,
  `write_gate`, маппинг ошибок), `action_ring.rs` (сессии, `_GRACE`,
  `HOLD_TO_CHOOSE`, `Ledger`-семантика), `observable.rs`, `hardware.rs`
  (`DeviceOp::run/run_in_turn/run_in_order`, таймауты, подтверждение
  юнит-ID), `orchestrator/` (`pick_current`, `write_light`, `lights.rs`,
  `refresh_inventory_inner`), `event_monitor.rs`, `backlight_overlay.rs`,
  `watchers/pairing.rs`.
- `gearport-cli`: `cmd/g710.rs` (дерево команд, `confirm_write_gate`,
  `parse_hex`/`parse_hex16`, `status_json`, `write_json_string`),
  `agent.rs` (клиентский бюджет вызова).

Реальные прогоны тестов на HEAD (все зелёные, 0 падений):

| Крафт | Команда | Результат |
|---|---|---|
| `gearport-ipc` | `cargo test -p gearport-ipc` | 52/52 (11 lib + 41 `wire_format`, включая `protocol_version_is_pinned` = 49 и позиции методов) |
| `gearport-agent-core` | `cargo test -p gearport-agent-core --lib` | 969/969 |
| `gearport-agent` | `cargo test -p gearport-agent` | exit 0; `tray_model`-фильтр: 25/25; mock: 40/40 |
| `gearport-cli` | `cargo test -p gearport-cli --lib` | 441/441 |

## Проверки по темам задания

1. **Несовпадение PROTOCOL_VERSION** — нет: единый источник
   `gearport-ipc/src/ipc.rs:36-40` (v49); сервер (`server.rs:183-185`)
   и мок берут его же; пин в `wire_format.rs:49` зелёный; `Identity`
   (`succession`) отдаёт ту же версию.
2. **Дедлоки/таймауты** — явных нет: хендшейк 2 c (`client.rs:41`),
   бюджет вызова CLI 5 c (`agent.rs:24`), запись 5 c (`hardware.rs:107-111`),
   hold 20 c + 5 c (`action_ring.rs`), лицензия 5 с
   (`hardware.rs:138-140`, `receive_before_capture`); локи в
   `orchestrator`/`lights.rs:250-266` берутся последовательно
   (claim -> аренда записи -> освобождение -> результат), без двойного
   владения.
3. **Паника на закрытом сокете** — не найдено: ответы `oneshot`
   обрабатывают ошибку (`server.rs:1410-1437`); `Observer`/`Ledger`
   дропают только неактуальные ответы (`client.rs:528-551`); `takeover`
   без паник; `unwrap()`-кандидаты — в тестовых бинарях
   (`binary_watch/relaunch.rs`, `mock_agent`), не в рантайме агента.
4. **Потеря ответа** — нет: `Ledger` движется только вперёд, каждый ответ
   ре-армит следующий запрос с `since = seen` (`client.rs:615-657`),
   смена соединения сбрасывает курсор на 0.
5. **Неверная сериализация** — нет: golden-тесты байт-в-байт зелёные;
   `G710Request`/`G710Response`/`G710CommandError` — `append-only`,
   позиция `run_g710` = 0x3b зафиксирована тестом; исправление v24
   (`registry_model_id` всегда кодируется) на месте.
6. **Неверный выбор устройства** — нет: `pick_current`
   (`orchestrator/devices.rs:105-121`) покрывает офлайн-сохранённый
   слот, первый онлайн-HID++, сохранённый и нулевой случай; тесты
   `device_list.rs`; дополнительно `DeviceOp::confirming`
   (`hardware.rs:360-370`) не даёт записать в чужое юнит-ID.

## Находки

### N1. LOW (документация): устаревшее утверждение о падающих тестах
`docs/reports/0.1.0-g710-ipc.md:87-99` заявляет 4 падения
`tray_model::tests::controls` как пре-существующий дефект ветки. На
HEAD `eab7480b` не воспроизводится: `cargo test -p gearport-agent
tray_model` — 25 passed, 0 failed. Ожидаемая строка
`"…Change it in Gearport."` совпадает с каталогом
(`gearport-ui/locales/en.toml:1099`) и литералом теста
(`gearport-agent/src/tray_model/tests.rs:1274`). Что было правдой на
ветке 0.1.0, с тех пор исправлено; отчёт — единственный след расхождения. Починка: сноска в отчёте 0.1.0 (только документация).

### N2. LOW (сигнал, дизайн): неограниченное ожидание в `PairingManager::cancel`
`gearport-agent/src/pairing.rs:64-79` и `:109-126`: `cancel()` ждёт
`completion.changed().await` без дедлайна; канал завершается только
терминальным событием (`send` не используется — сам факт закрытия).
Если воркер-watcher жив, но не выдаёт терминального апдейта (застрявший
HID-устройство, не отвечающий на `PairingControl::Cancel`), хендлер
`cancel_pairing` зависает без ограничения: у CLI есть бюджет 5 c
(`gearport-cli/src/agent.rs:24`), но сам RPC не ограничен, и сессия не
освобождает сессию до терминала. Воспроизведение: активная сессия
сопряжения + устройство, игнорирующее отмену (теоретически возможно на
замаренном USB-стеке); тест-детерминизм отсутствует — заявляю как
дизайн-сигнал, а не подтверждённый дефект. Вариант правки: дедлайн на
`completion` (по образцу `PAIRING_LEASE_TIMEOUT`) с принудительным
`dismiss` по истечении.

### N3. INFO: двойное представление LED между GUI и CLI
`G710Request::Leds { bits }` (IPC) принимает необъявленный ниббл
`<= 0x0f` (`g710.rs:116-126` — `leds_intent` отклоняет `bits > 0x0f`),
а `gearport-cli g710 leds` принимает байт провода (`0x30`,
`cmd/g710.rs`). Различие только в комментариях; перепутанные входы
отказывают симметрично и воспроизводимо:
`execute(G710Request::Leds { bits: 0x30, confirm: true })` ->
`Err(G710CommandError::Encoding)`. Не дефект, но вероятный источник
ошибок при доработке контракта.

## Итог

Блокирующих дефектов в заданной области на HEAD `eab7480b` не найдено:
все тесты целевых крейтов зелёные, протокол единый и зафиксированный
байтовым эталоном, таймауты ограничены, выбор устройства покрыт тестами.
Найдено: 1 устаревший документационный след (N1), 1 дизайн-сигнал без
детерминированного воспроизведения (N2), 1 информационное замечание
(N3).

## Воспроизведение

```
cargo test -p gearport-ipc          # 52/52
cargo test -p gearport-agent-core --lib   # 969/969
cargo test -p gearport-agent        # exit 0; tray_model: 25/25; mock: 40/40
cargo test -p gearport-cli --lib    # 441/441
```

(переменные: `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`,
`PATH` с `C:\Users\Greensneak\.cargo\bin`; каталог `D:\work\gearport-wt\w6`)
