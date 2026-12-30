# wave47: fix-cli-receiver-light (`receiver pair bolt --address`, `light list` серийник)

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w4`,
ветка `wave47/w4`, база `3c8fd49d` (merge wave46: wave46/w8).
Зона: `crates/gearport-cli/src/cmd/{receiver,light}.rs`.
Исправлены находки волны 46 (Часть 1) F-2 и F-3
(`docs/reports/bugs-wave46-1-cli.md`), категория MEDIUM.

## 1. F-2 (MEDIUM): паника `receiver pair bolt --address`

Проблема: `bolt_address` (`cmd/receiver.rs`) чистил строку от `:`/` `
(`replace` — корректно, посимвольно), но мерил длину **в байтах** и
резал `&clean[i*2..i*2+2]` **байтовыми индексами**. На вводе, где 12
байт UTF-8 набираются смешанными ASCII и многобайтовыми символами,
граница среза попадала внутрь символа — паника `byte index is not a char
boundary` вместо штатной ошибки, причём на обоих путях (`pair()`
`--dry-run` и `live_pair()` `--confirm`), до обращения к железу.

Исправление: после очистки добавлена проверка
`clean.is_ascii() && clean.bytes().all(is_ascii_hexdigit)` — любой
не-ASCII или не-hex ввод теперь даёт именованную ошибку
`--address не является корректным hex: {...}` (сообщение цитирует
ввод), длина по-прежнему проверяется до срезов. Байтовый срез
выполняется только на заведомо ASCII-строке, паника недоступна.
Логика и сообщения для валидного ввода (12 hex, с `:`/` `-разделителями,
любой регистр) не изменились.

Тесты (`cmd/receiver.rs`, `mod tests`):

- `bolt_address_parses_the_documented_shapes` — валидные формы
  (`aabbccddeeff`, `AA:BB:CC:DD:EE:FF`, `aa:bb:...`, `aa bb ...`)
  дают ожидаемый `[u8; 6]`;
- `bolt_address_rejects_wrong_length_and_non_ascii_instead_of_panicking`
  — ровно тот воспроизводитель F-2: 12-байтовый ввод `a` + 5×`е`
  (смешанный ASCII+кириллица, границы срезов внутри символов) —
  ошибка, не паника; также 11/13 символов, пустая строка,
  не-ASCII гомоглифы `а/е/і/о`, `g` (не-hex);
- `bolt_address_errors_are_named_not_silent` — сообщение цитирует
  ввод для обоих классов ошибок.

## 2. F-3 (MEDIUM): `light list` печатал серийник

Проблема: строка `light list` выводила `address.identity` открыто —
серийник устройства (или временная OS-нода), хотя остальные команды
(`devices`, `receiver slots`, `mic`) по умолчанию скрывают
приватные поля (`(private)`/`<redacted>`, `SerialPolicy`)
(`devinfo-contract` §4).

Исправление: `light list` получил те же два флага, что и
`receiver slots` — `--include-private` и `--redact-serial`
(взаимно исключающие), источник политики — общий
`crate::cmd::devices::SerialPolicy` (без второго определения):

- по умолчанию (`Suppress`): `(private)` вместо серийника;
- `--redact-serial`: `<redacted>` (маркер присутствия);
- `--include-private`: значение как донесено (диагностика).

Матчер `select()` (`--device` по подстроке имени/identity) — это
ввод пользователя, а не печать: серийник в вывод не попадает,
оставлен без изменений. `detect`/`status`/`plan`/`apply`
печатают только имя, VID:PID и usage — приватных значений нет
(проверено построчно). `receiver`-путь уже под `SerialPolicy`
(`SlotsArgs`, тесты покрыты) — изменений не потребовалось.

Тесты (`cmd/light.rs`, `mod tests`):

- `light_control_surface_parses_into_commands` — `list` парсится
  с `ListArgs { include_private: false, redact_serial: false }`,
  каждый флаг по отдельности, и оба вместе конфликтуют (clap);
- `list_identity_is_masked_by_default_and_honors_the_flags` —
  три политики дают `(private)` / `<redacted>` / значение;
- `list_args_map_the_privacy_flags_to_a_serial_policy` —
  маппинг флагов в `SerialPolicy`.

## 3. Верификация

`cargo-msvc.cmd test -p gearport-cli` (VsDevCmd amd64,
`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`): 446 тестов,
0 провалов, `CARGO_EXIT=0` (441 база + 5 новых: три на
`bolt_address`, два на `light`-политику; плюс обновлённый
`light_control_surface_parses_into_commands`). `cargo clippy
-p gearport-cli --all-targets -- -D warnings` — 0 замечаний;
`cargo fmt -p gearport-cli -- --check` — чисто.

## 4. Итог

Две MEDIUM-находки закрыты; оба пути теперь дают именованные
ошибки и маскированный вывод по умолчанию. F-1 (HIGH) и остальные
находки волны 46 — вне зоны этой ветки.