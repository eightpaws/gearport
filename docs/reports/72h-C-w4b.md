# 72h-C-w4b — WP2: API списка слотов ресивера

Дата: 2026-12-28 · Ветка: wave13/w4 · Зона: crates/openlogi-device/**

## Что сделано

Новый модуль `crates/openlogi-device/src/slots.rs` (+ реэкспорт в `lib.rs`):

- `ReceiverSlot { index, paired, device_id: Option<u32>, name: Option<String> }` —
  описание одного слота ресивера (1-based индекс; `paired` по ненулевому
  unit-id, как в `inventory::probe::bolt`).
- Чистые парсеры ответов `0xB5/0x5N` и имён:
  - `parse_pairing_reply(index, reply)` — тело ответа длинного регистра
    (echo-байт, статус, wpid LE, unit-id LE 4 байт); обрезанный ответ
    деградирует в пустой слот, а не паникует;
  - `parse_bolt_codename(first, second)` — двухчанковый Bolt-ном
    (`[sub, chunk, len, data..]`), лишний/неэхо-чанк игнорируется, длина
    clampится к фактически присутствующим байтам;
  - `parse_unifying_codename(reply)` — формат `[sub, len, data..]`,
    clamp вместо overread, не-UTF8 → `None`.
- `list_receiver_slots(&HidppChannel)` — обход слотов `1..=MAX_SLOTS`
  (`openlogi_device_registry::receiver::BOLT_PAIRING_SLOTS`), чтение
  `0xB5/0x50|slot`, best-effort чтение имени (Bolt `0x60+`, таймаут 250 мс,
  затем fallback на Unifying `0x40+n-1`). Если ни один слот не прочитан —
  `SlotsError::Register`.
- Ошибки: `SlotsError` (этот модуль), не дублируется в `PairingError`.

## Чем проверено

- `cargo test -p openlogi-device` — 884 passed, 0 failed (11 новых тестов
  `slots::tests::*` на синтетических байтах: пустой/паренный слот,
  обрезанный ответ, длинный/неэхо/переполненный codename, Unifying clamp,
  не-UTF8, согласованность `MAX_SLOTS` с реестром).
- `cargo clippy -p openlogi-device --all-targets -- -D warnings` — чисто.
- `cargo fmt -p openlogi-device` — применён.
- Сборка/тесты запускались с `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`
  и `~/.cargo/bin` в PATH — то же окружение, что задаёт
  `D:\work\gearport\cargo-msvc.cmd` (скрипт в текущей оболочке не стартовал,
  причину не локализал; эквивалентность окружения подтверждена).

## Откат

`git revert` коммита `wave13: receiver-api` — изменения аддитивны
(один новый файл + две строки в `lib.rs`).