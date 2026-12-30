# Wave 50 — поток w7: аудит CLI / HID++ / device / device-registry

Дата: 2026-12-29. Ветка: `wave50/w7`, база `6769d7b3`.
Зона: `crates/gearport-cli` (devices, receiver, light, advice, mic, battery, diag,
fixture), `crates/gearport-hidpp`, `crates/gearport-device`,
`crates/gearport-device-registry`.
Метод: read-only; цитаты и строки проверены `rg`/`sed` по текущему дереву.
Не дублирует находки волн 47-49 (`cli-F1..F7`, `guard-*`, `desktop-*`,
`advise-*` закрыты ранее; см. `docs/reports/bugs-summary.md`).

## Находки (подтверждённые)

### w7-1 — P2 — help `receiver slots` обещает маркер "RED", код печатает `<redacted>`

- Путь: `crates/gearport-cli/src/cmd/receiver.rs:122-123` (текст помощи),
  `crates/gearport-cli/src/cmd/devices.rs:99` (значение маркера),
  `crates/gearport-cli/src/cmd/receiver.rs:385-388` (`slot_detail`).
- Дословно, `receiver.rs:122-123`:

      /// Mask slot unit ids and stored names with "RED" instead of hiding
      /// them, so a reader can tell "withheld" from "empty".

- Дословно, `devices.rs:99`:

      const REDACTED: &str = "<redacted>";

- Сценарий сбоя: документация контракта и `devinfo-contract.md` §4 фиксируют
  маркер `<redacted>`; `slot_detail` использует `mask_serial(.., Redact)` из
  `devices.rs`, то есть печатает `<redacted>`. Help-строка `receiver slots
  --redact-serial` обещает маркер `RED`, которого в выводе нет. Потребитель,
  разбирающий вывод по обещанному токену ("RED"), не найдёт его; user-facing
  контракт маскирования расходится между `receiver slots` (текст помощи) и
  фактическим выводом.
- Как воспроизвести: `gearport receiver slots --help` — в описании
  `--redact-serial` фигурирует "RED"; затем `gearport receiver
  slots --redact-serial --json` — в `slots[].device_id`/`slots[].name`
  маркер `<redacted>` (тот же, что в `devices --redact-serial`).
- Тест: сравнить help-текст с фактическим маркером —
  ассерт, что `--redact-serial`-хелп `receiver slots` содержит
  `<redacted>`, либо переписать докстринг на `<redacted>` (минимальная
  правка, поведение не меняется).

### w7-2 — P2 — `receiver pair --confirm`: паника сессии показывается как "ресивер не ответил"

- Путь: `crates/gearport-cli/src/cmd/receiver.rs:916` и `:933`.
- Дословно, `receiver.rs:916`:

      if let Ok(Err(error)) = handle.await {

- Дословно, `receiver.rs:933`:

      let error = failure.unwrap_or(PairingError::Timeout);

- Сценарий сбоя: `live_pair` спавнит `run_pairing` и ждёт событий из
  `event_rx`. Если задача сессии паникует или её прерывают, `handle.await`
  возвращает `Err(JoinError)`; `if let Ok(Err(..))` эту ветку молча не
  берёт, `failure` остаётся `None`, и пользователь получает
  `PairingError::Timeout` ("ресивер не ответил за отведённое время сессии")
  вместо настоящей ошибки или краха. Диагностический путь скрывает источник
  сбоя: секунда на секунду выглядит как обычный таймаут.
- Как воспроизвести: юнит-тест на разветвление: `handle` паникует
  (например, `tokio::spawn(panic!())`), и показать, что `live_failure`
  даёт `Timeout`, а не настоящую ошибку сессии. На живом железе требует
  паники внутри `run_pairing`.
- Тест: разобрать `JoinError` отдельно от `Err(PairingError)` и выдать
  именованную ошибку сессии (или прокинуть причину), а не `Timeout`.

## Гипотезы (не подтверждены, на будущее)

- H1 — `gearport-device/src/slots.rs:147` (`read_codename`): для Unifying
  ресивера на каждый слот первым идёт Bolt-чтение `0x60+(n-1)` (два
  раунда), и лишь при неудаче — Unifying `0x40+(n-1)`. Лишний трафик
  регистров `0xB5` на каждый слот; по поведению не ломает (клампы и
  `from_utf8(...).ok()` в `parse_bolt_codename`/`parse_unifying_codename`
  корректны, тесты есть). Стоимость - медленнее `receiver slots` на
  Unifying; кандидат на оптимизацию, не баг.
- H2 — `gearport-hidpp/src/receiver.rs:96-99` (`detect`): `.ok()`
  превращает ошибку `Receiver::new` (сбой чтения регистров) в `None`,
  то есть "ресивер не найден" смешивается с "не ресивер". Диагностический
  путь; в основном коде `gearport-hid` ошибки своей дорогой. Кандидат на
  явный `Result`, если `detect` когда-нибудь используется в диалаг-ветках.

## Что проверено и признано чистым (ложные срабатывания)

- `receiver.rs:796-810` `bolt_address`: длина/ASCII/hex-гейт до среза;
  тесты есть (волна 47, cli-F2) - не баг.
- `mic.rs:99-110` `parse_percent`: только цифры, `+50` отклоняется
  (cli-F7 закрыт) - не баг.
- `receiver.rs:1028` и `live_unpair`: `--slot 0`/`>MAX_SLOTS`
  отклоняются в dry-run и в live - не баг.
- `hires_wheel.rs:32-62`: `min_payload_len` отбрасывает короткий
  рапорт до индексации - не баг.
- `device_friendly_name.rs:55-70` / `device_type_and_name.rs:51-65`:
  цикл ограничен `count as u8`, длина чанка фиксирована - не баг.
- `slots.rs` (`parse_pairing_reply`, `parse_bolt_codename`,
  `parse_unifying_codename`): клампы длины, `.get()`, `from_utf8` - не баг.
- `pairing/notification.rs` и `bolt/event.rs`: фиксированные `[u8;17]`,
  `checked_add`, `get(..)?` - не баг.
- `devices.rs` `mask_serial`/`project_private_fields`/`camera_audio_sections`:
  контракт `<redacted>`/`null` соблюдён - не баг (кроме хелпа w7-1).
- `diag/hidpp.rs` `parse_call`: чётность, лимит `RAW_FEATURE_PARAMS`,
  у_err на не-ASCII - не баг.
- `advice.rs`, `battery.rs`, `list.rs`: деградация через `Option`/`.ok()`
  с явным текстом - не баг.

## Покрытие

- Прочитано/просканировано: ~35 файлов (CLI: `main/lib/agent`,
  `cmd/receiver.rs` (полностью), `cmd/devices.rs`, `cmd/light.rs`,
  `cmd/mic.rs`, `cmd/battery.rs`, `cmd/advice.rs`, `cmd/diag.rs` +
  `diag/hidpp.rs`/`wheel.rs`, `cmd/fixture.rs` + `target_selection.rs`;
  hidpp: `feature.rs`, `receiver.rs`, `receiver/bolt.rs`,
  `receiver/unifying.rs`, `receiver/bolt/event.rs`, `feature/hires_wheel.rs`,
  `feature/device_friendly_name.rs`, `feature/device_type_and_name.rs`,
  `feature/adjustable_dpi.rs`, `channel/pending.rs`, `channel/message.rs`;
  device: `pairing.rs`, `pairing/notification.rs`, `slots.rs`,
  `write/lighting.rs`, `write/dpi.rs`; device-registry: `receiver.rs`),
  плюс сквозные `rg`-проходы по всем четырём крейтах.
- Строк в зоне: 114 535 (по `wc -l`); построчно прочитано ~4 000,
  остальное - поисковыми проходами по шаблонам.
- Кандидатов на проверку: ~20 (парсинг адресов/процентов/имён, `--json`,
  паники на не-ASCII/длине, срезы и индексация, `as`-касты, пути и файлы,
  `let _ =` на `send`/`Result`, `.ok()`/`flatten`, таймауты pairing,
  байты HID++ запросов/ответов, слоты ресивера, маскирование серийных).
- Находок подтверждено: 2 (w7-1, w7-2); гипотез: 2 (H1, H2).
- Ложных срабатываний после проверки: 10+ (см. раздел выше).

## Итог

Парсинг и маскирование в зоне после волн 47-49 закрыты плотно: паник на
входных данных видно мало, срезы и UTF-8 гейткианы на месте. Реальные
остатки - рассинхрон хелпа с фактическим маркером (w7-1) и
потеря причины паники сессии за `Timeout` (w7-2). P0/P1 не найдено.