# WP3 (wave17/w3): `gearport receiver slots --json` - потребитель таблицы слотов

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w3`, ветка `wave17/w3`.
Зона: `crates/gearport-cli/**`; `crates/gearport-cli/src/cmd/devices.rs` не
трогал (занят другим потоком, его слот-логика волны 12 не тронута).

## Что сделано

Новый модуль `crates/gearport-cli/src/cmd/receiver.rs`
(351 строка) и +5 строк в `cmd.rs` (модуль, вариант `Receiver`, диспетч).
Подкоманда `gearport receiver slots [--json]` (в бинарях `gearport` и
`gearport` - общая либа) выводит живую таблицу слотов каждого
подключенного ресивера, только чтение:

- Нода ресивер - только найденная в реестре (`find_receiver(v, p)`,
  `gearport-device` → `gearport-device-registry`); дочерние узлы спаренных
  устройств отбрасываются.
- Канал открывается `backend.open_hidpp`, чтение идёт
  `gearport_device::list_receiver_slots` (`0xB5/0x5N` + кодовое имя) из
  `crates/gearport-device/src/slots.rs` (API-заготовка волн 13-16
  «потребителей нет» - назначен этот подкоманде).
- Регистры читаются под `lock_receiver_registers`
  (`RECEIVER_REGISTER_TIMEOUT = 10 s`): нода, чью фазу держит другой
  процесс Gearport, пропускается с пометкой в stderr.
- Таблица: имя и ёмкость из реестра (`receiver_display_name`,
  `pairing_slots()`: Bolt/Unifying = 6, Nano/Lightspeed = `null`),
  по слоту - имя или «пусто».
- JSON: `{"schema_version": 1, "count": N, "receivers": [{"name",
  "vendor_id", "product_id", "brand", "capacity", "slots": [{"index",
  "paired", "device_id", "name"}]}]}`; бренд - строчные метки
  (`bolt`/`unifying`/`nano`/`lightspeed`), словари как в `devices.rs`.
- macOS: перед первым чтением - `input_monitoring::request()`, как у
  `diag` (прямое открытие устройств).
- Ошибки чтения по ресиверу не роняют команду: пометка в stderr,
  остальные ресиверы в отчёте.

## Проверка (только `D:\work\gearport\cargo-msvc.cmd`, MSVC stable)

1. `cargo-msvc.cmd test -p gearport-cli` - 288 passed, 0 failed
   (6 новых тестов: разбор `receiver slots` с `--json` и без, отклонение
   `--device`/`--all-slots`/`--write`/позиционных аргументов; проекция
   C547 → `capacity: null` + слоты, C548 → `capacity: 6`; бренды по
   всему реестру; формат ID).
2. `cargo-msvc.cmd clippy -p gearport-cli --all-targets --no-deps --
   -D warnings` - единственный ошибки: 3 предшествующих `expect()`
   в `devices.rs` (волна 16, `20699ef4`, вне зоны; в `cmd/devices.rs`
   из-за занятости файла не правлю). В графе воркспейса - известный
   клиппи-борг `gearport-migrate` (`72h-итог.md`).
3. Живой прогон `gearport receiver slots` на этой машине (C547 +
   G502 X): нода найдена (`USB Receiver (c547)`), фаза взята,
   `0xB5`-чтение не дало слотов - «no pairing slot could be read»,
   пометка в stderr. Ожидаемо для этой машины: `lghub_agent` в
   конфликте (риск §7 `docs/specs/receiver-slots.md`); поведение
   команды честное, фатальных кодов нет.
4. `gearport receiver slots --help` - только справка, без
   побочных эффектов, подпись «Read-only» присутствует.

## Артефакты (SHA-256)

- `crates/gearport-cli/src/cmd/receiver.rs`
  `f70378f817d85be7bdd9c7023e29e4a9ab4e0e9241eaed82393ac9c67d6276f6`
- `crates/gearport-cli/src/cmd.rs`
  `4be2596812fffd86286b0ef9f71e2b796356884d57462f885209c2f74d91d70b`
- `docs/reports/72h-C-w3g.md` - этот отчёт.

## Ограничения

- Живой прогон с успешным чтением слотов на этой машине не
  возможен (G HUB в конфликте); проверка - тесты проекции на
  синтетических данных и честное поведение на живом C547.
- Продолжение темы: сводка слотов в `settings -> Receivers`
  (волна 12, `devices.rs`) остаётся; здесь - отдельная команда
  для слотов, спека `receiver-slots.md` §6 п.2 «Сводка слотов в CLI»
  закрыта.

## Итог

WP3 выполнен: `gearport receiver slots --json` - read-only список
слотов ресивера через `gearport_device::list_receiver_slots`,
потребитель API из волн 13-16; тесты 288/288, клиппи новой
долга не добавил, `devices.rs` и чужие файлы не тронуты.