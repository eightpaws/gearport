# G710+ (046d:C24D): живая проверка и исправление `g710 remap` (w2 / wave27)

Дата: 2026-12-28 · Машина: Windows 11, сборка через `D:\work\gearport\cargo-msvc.cmd` ·
Ветка: `wave27/w2` (HEAD `121565fa`).

## 1. Что проверено на живом железе (read-only)

Клавиатура G710+ подключена (USB), `products = ["Gaming keyboard G710"]`,
`oid usage_page = 0xff00`.

| Проверка | Команда | Результат |
|---|---|---|
| Список устройств | `gearport devices --json` | G710 виден: `category: standalone`, `kind: keyboard`, `transport: "raw"`, `serial: null`, `g710: { leds: "0x02", m_keys_lit: 1, game_mode: null, backlight_report: 0 }` |
| Снимок состояния | `gearport g710 status` | LEDs `0x02` (1 из 4 бит), `backlight report: 0x00`, `game mode: not read`, `notes: feature 5: expected 7 bytes, got 8` |
| Pre-state | `gearport g710 backup` | `feature 6: 0x20`, `feature 8: 0x00`, `feature 9: 0x000000000000ff0000000000`, та же заметка про feature 5 |
| Живой зонд (пример) | `cargo run -p gearport-legacy --example g710_live` | Вывод идентичен `hw-g710-live.md`; `read-only: no write, no set - the keyboard is untouched` |
| Игнорируемый интеграционный тест | `cargo test -p gearport-legacy --test g710_live -- --ignored` | 1 passed (только `get_report(3)` и `get_feature(6/8)`) |
| Реплей фикстуры | `gearport diag legacy --fixture fixtures/raw-hid/g710-001/records.json` | `19 шагов, все декодированы и совпали` (8 кейсов G-key, 9-я карта 2 байта/ключ, событие 0x21, `0501194951ffff -> on`) |
| `diag legacy` про живое устройство | — | Флага `--live` нет; `diag legacy` работает только по `--fixture` (файлу). Команда не открывает HID, так что в этом смысле она тоже read-only. |

Вывод `status`/`backup`/пример совпадают с `docs/reports/hw-g710-write.md`
практически байт в байт (LED `0x20` = нибл `0x02`, backlight `0x00`,
`feature 9: 0x000000000000ff0000000000`). Заметка про feature 5 (8 байт
вместо 7) воспроизводится один в один: устройство отвечает `05 01 19 49 51 ff ff ff`
на `get_feature(5)`. Длину кадра не меняли - решение ждёт USBPcap-захвата
(`hw-g710-live.md`, вывод 3): менять 7 на 8 без захвата означало бы подогнать
декодер под один кадр.

Команды записи (`g710 leds`, `backlight`, `game-mode`, `profile`, `remap`)
в этом прогоне НЕ запускались - задача требовала только read-only записи
на клавиатуру; их поведение подтверждено юнит-тестами и сессией `w3/wave26`.

## 2. Явный баг: `gearport g710 remap` клал 1 байт на клавишу

### Симптом (воспроизведён)

```
$ gearport g710 remap 0x3a 0x3b 0x3c
Error: the remap table is not 2 bytes per key
Caused by: expected 2 bytes, got 3
```

`parse_hex` в `crates/gearport-cli/src/cmd/g710.rs` возвращал `u8`, и каждый
usage попадал в payload как `u8::to_le_bytes()` - **один байт**. Feature 9
требует **два байта на клавишу** (LE, `g710-hidpp10-ids.md`, строка 6;
`encode_gkey_mapping` в креете кладёт `u16::to_le_bytes()`).

Почему это опаснее, чем просто ошибка нечётной длины:

* чётное число аргументов проходило `decode_gkey_mapping` (4 байта = 2 записи)
  и **молча записывалось на клавиатуру** искажённой таблицей, например
  `0x0049 0x004a` -> одна запись `usage = 0x4a49`;
* значения больше `0xFF` (`0x0349`, `0x0120`) вообще не парсились как `u8`.

### Исправление (single source of truth)

Решение о байтовой раскладке feature 9 принадлежит крейту, а не CLI-обёртке;
обёртка пересобирала его сама - это и был корень бага (AGENTS.md, "Single
source of truth"). Исправлено в двух местах:

1. `crates/gearport-legacy/src/mapping.rs`: новая публичная функция
   `remap_table_from_usages(&[u16]) -> Result<Vec<GKeyMapping>, LegacyError>` -
   собирает таблицу 2-байтовыми LE-записями, пустой список -> `BadLength`.
   Экспорт через `lib.rs`.
2. `crates/gearport-cli/src/cmd/g710.rs`: подкоманда `Remap` парсит usage
   как `u16` (`parse_hex16`) и строит таблицу через
   `gearport_legacy::remap_table_from_usages`; документация `RemapArgs`
   поправлена (пример `0x003a..0x003f` = F1..F6 - дефолтная таблица).

### Тесты (8 новых)

`gearport-legacy` (83 -> 86 либ-тестов):

* `remap_table_from_usages_builds_two_byte_entries` - 6 usages -> 6 записей,
  payload байт-в-байт равен дефолтной таблице `3a00 3b00 3c00 3d00 3e00 3f00`;
* `remap_table_from_usages_round_trips_through_the_decoder` - `0x0049`, `0x004a`,
  `0x0349` переживают круг через декодер без обрезки;
* `remap_table_from_usages_rejects_an_empty_list` - `BadLength` на пустой список.

`gearport-cli` (358 -> 362 теста):

* `hex16_parsing_keeps_the_full_usage_width` - `0x0349` парсится, `10000` (>16 бит) падает;
* `the_remap_table_carries_two_bytes_per_usage` - ровно тот путь, что ломался:
  3 usages -> 3 записи -> `3a00 3b00 3c00`;
* `an_empty_remap_is_refused_before_any_write` - отказ до открытия сессии.

Прямая запись на клавиатуру как доказательство фикса НЕ выполнялась (задача:
read-only); путь проверяется юнит-тестами и живым сценарием `w3/wave26`
(`g710_control` теперь идёт через `remap_table_from_usages` в подготовки плана).

## 3. Что осталось с `hw-g710-write.md`

* Пункты 1-2 (только чтение) - подтверждены живым прогоном, см. выше.
* Пункты 3-7 (записи: `leds 0x20`, `backlight 0x00`, `0501194951ffff`, remap
  `9 -> 2 -> 1` + откат) - не пере-проверялись намеренно (задача без записи);
  выводы `Verified/Failed`, `NotTrusted (Suppressed)` остаются доказательством
  сессии `w3/wave26` (2026-12-26).
* Заметки по фиче 8 (`GET` отвечает дефолтом, `BacklightCache` - авторитет) и
  фиче 5 (`expected 7 bytes, got 8`) воспроизвелись без изменений.

## 4. Итоги прогонов

| Прогон | Результат |
|---|---|
| `cargo test -p gearport-legacy` | 86 + 5 (decode_corrupt) + 3 (replay), все зелёные, 2 живых игнорируемых |
| `cargo test -p gearport-cli` | 362 tests, 0 failed |
| `cargo test -p gearport-qa` | 35 + 3 + 3, все зелёные (потребитель публичного API крейта) |
| `cargo clippy -p gearport-legacy -p gearport-cli --all-targets -- -D warnings` | чисто (единственное предупреждение - предсуществующий `unused_workspace_package_fields` в корневом манифесте, вне зоны) |
| `cargo fmt --check` (изменённые крейты) | чисто |

## 5. Повторить прогон

```sh
cd D:\work\gearport-wt\w2
D:\work\gearport\cargo-msvc.cmd test -q -p gearport-legacy
D:\work\gearport\cargo-msvc.cmd test -q -p gearport-cli
D:\work\gearport\cargo-msvc.cmd test -p gearport-legacy --test g710_live -- --ignored
D:\work\gearport\cargo-msvc.cmd run -p gearport-legacy --example g710_live
D:\work\gearport\cargo-msvc.cmd run -p gearport-cli -- devices --json
D:\work\gearport\cargo-msvc.cmd run -p gearport-cli -- g710 status
D:\work\gearport\cargo-msvc.cmd run -p gearport-cli -- g710 backup
D:\work\gearport\cargo-msvc.cmd run -p gearport-cli -- diag legacy --fixture fixtures/raw-hid/g710-001/records.json
```

Живые З А П И С И (если когда-нибудь понадобится) - только через
`apply_live` (`backup_live -> запись -> верификация -> откат`), как в
`w3/wave26`.