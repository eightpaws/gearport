# 72h-C - WP5 (w3b): крейт `gearport-legacy`, read-only декод G710+

Дата: 28.12.2026. Ветка: `wave4/w3` (worktree `D:\work\gearport-wt\w3`).

## Что сделано

Новый крейт `crates/gearport-legacy` - декодер сырых LGS-репортов G710+
(046d:c24d, usage page 0xff00). По `docs/specs/g710-hidpp10-ids.md` (секция
0) G710+ не отвечает ни на одну функцию HID++ 1.0/2.0, поэтому «legacy
HID++ 1.0» здесь означает сырые вендор-репорты, а не ветку `openlogi-hidpp`.
Крейт строго read-only: только разбор принятых байтов, ни один вызов не
открывает HID-хендл и не пишет в устройство.

Модули:

1. `events.rs` - report 3 (4 байта): `Report3::decode` + `Key3Event`
   (G1-G6, M1-M3, M-R). Байтовый код - 0x01..0x06 / 0x11..0x13 / 0x21;
   неизвестный код - ошибка `UnknownCode`, а не тихий фолбэк. Формат
   помечен `[гипотеза]`: по jk8978 события идут в report 3, но точная
   битовая раскладка ожидается после USBPcap ( Specs, раздел 5).
2. `led.rs` - feature 6: `decode_leds` (value 0 >> 4, по jk8978),
   `LedBits` (нibble 0..=0x0f), `MKeyState` (счётчик горящих бит без
   угадывания раскладки M1/M2/M3/M-R). `[гипотеза]` для битовой раскладки.
3. `backlight.rs` - feature 8: `BacklightCache`. GET всегда возвращает
   дефолт (баг из jk8978/K900), поэтому крейт хранит кэш яркости на
   стороне хоста: `record_set` (последняя установка победила),
   `record_led_nibble` (наблюдение с репорта 6), `brightness()`.
   `DEFAULT_BRIGHTNESS = 0x00` - дефолт прошивки не подтверждён захватом.
4. `mapping.rs` - feature 9: `decode_gkey_mapping` (2 байта на клавишу,
   не 1 как на G510; usage - LE u16, по умолчанию G1-G6 -> 0x003a..0x003f,
   F1..F6, из `g710-protocol.md` секция 4), `is_mirror_disabled` (ровно
   13 нулевых байт), `GKEY_COUNT = 6`.
5. `game_mode.rs` - репорт `0x0305` (7 байт): `decode_game_mode`,
   `GameModeState::{Off, On}`. В `g710-hidpp10-ids.md` (строка 7) текст
   говорит «7 байт», а перечисление содержит на один `0xff` больше; крейт
   следует тексту спеки (7 байт), расхождение помечено `[гипотеза]` -
   подтверждение захватом (сценарий 5).
6. `error.rs` - `LegacyError { BadLength, UnknownCode }` (thiserror);
   `#[non_exhaustive]`.

Идентичность в `lib.rs`: `LOGITECH_VENDOR_ID = 0x046d`, `PRODUCT_ID =
0xc24d`, `USAGE_PAGE = 0xff00` (реестр `openlogi-device-registry`/
`g710.rs` - чужая зона волны, не тронут; крейт не дублирует
`matches_g710`, только константы).

Запись в устройство отсутствует по построению: в крейте нет зависимостей
кроме `thiserror`, нет ввода-вывода, все публичные функции - чистый
разбор байтов.

## Чем проверено

- `cargo-msvc.cmd check -p gearport-legacy` - OK.
- `cargo-msvc.cmd test -p gearport-legacy` - 31 тест, 0 провалов
  (синтетические байты: все коды событий G/M/M-R, граничные 0x06/0x13,
  зазор 0x07, некорректная длина, неизвестные коды, сдвиг LED, пустой
  payload, 12/13-байтные зеркальные последовательности, префикс/суффикс
  игрового режима).
- `cargo-msvc.cmd clippy -p gearport-legacy --all-targets -- -D
  warnings` - чисто (после правок `is_multiple_of`, `u8::try_from`
  вместо `cast_possible_truncation`).
- Единственное предупреждение - пресуществующее `workspace.package.
  description`, не из этих правок.
- Корневой `Cargo.toml`: добавлен член `"crates/gearport-legacy"`;
  в этой волне больше никто его не правит.

## Известные ограничения

- Точные битовые раскладки report 3, feature 6 и длина `0x0305` не
  подтверждены захватом - см. `g710-hidpp10-ids.md`, раздел 9; типизация
  сохраняет сырые байты и отвергает неизвестные коды, так что захват
  поправит только интерпретацию, не-API-половинки.
- `usage_id` 2-го интерфейса неизвестен (строка 8, раздел 1 спеки);
  матричинг `matches_g710` - зона `openlogi-device-registry`, не тронута.
- Запись (G-клавиши, LED, зеркалирование) намеренно вне объёма: сначала
  USBPcap-захват (раздел 5 спеки).

## Коммит

`wave4: wp5-legacy` - `crates/gearport-legacy/` (новый: `Cargo.toml`,
`src/{lib,error,events,led,backlight,mapping,game_mode}.rs`),
корневой `Cargo.toml`, этот отчёт.