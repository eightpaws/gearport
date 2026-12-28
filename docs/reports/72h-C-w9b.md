# 72h-C-w9b: WP5 — `gearport-legacy`: чистые энкодеры set-запросов (G710+)

Дата: 28.12.2026. Ветка: `wave8/w9`, worktree `D:\work\gearport-wt\w9`.
Зона изменения: `crates/gearport-legacy/**`. Сборка и тесты — только
`D:\work\gearport\cargo-msvc.cmd`.

## Что сделано

Новый модуль `crates/gearport-legacy/src/encode.rs` — чистые функции для
set-направлений G710+: возвращают байты, никакого I/O. Задача называет
их «HID++ 1.0 запросами», но по `docs/specs/g710-hidpp10-ids.md` §0
G710+ не отвечает ни на один HID++ фич; это LGS-сырые репорты второго
интерфейса (usage page `0xff00`). «Запрос» — формулировка задачи;
байты ниже — протокольные.

- `encode_gkey_mapping(&[GKeyMapping])` — ремэп G-клавиш (feature 9):
  2 байта на клавишу, little-endian (не 1, как G510); не более
  `GKEY_COUNT` (6) записей. Пустой срез и более 6 записей дают
  `LegacyError::BadLength` (ожидаются 2 или 12 байт, получены 0 или
  16): энкодер не построит кадры, которые собственный декодер отверг бы.
- `MIRROR_DISABLE_PAYLOAD` — 13 нулевых байт отключения зеркаирования
  G-клавиш в цифровой ряд (feature 9). Данные, не логика;
  [`crate::mapping::is_mirror_disabled`] узнаёт этот payload с той же
  стороны.
- `encode_leds_value(LedBits)` — значение для поля `value[0]`
  (feature 6): ниббл сдвигается на `LED_REPORT_SHIFT` (4) — это и есть
  `leds << 4`; биты сверх низкого ниббла маскируются, потому что по
  проводу идёт один байт (0x0f -> 0xf0).
- `encode_backlight(u8)` — байт яркости (feature 8). GET-путь всегда
  отвечает дефолтом (строка 5 реестра), поэтому в документации
  зафиксировано требование: место вызова обязано записать то же
  значение в `BacklightCache::record_set` — кэш яркости и есть источник
  истины.
- `encode_game_mode(GameModeState)` — 7-байтный кадр `0x0305`
  `05 [state] 19 49 51 ff ff` (Windows-путь LGS; `05` — первый байт
  кадра, состояние — второй). Байты идут через те же `pub(crate)`
  константы, что и декодер: один источник истины у `encode_game_mode`
  и `decode_game_mode`.

Контракт всех энкодеров — обратимость: `decode_*(encode_*(x)) == x`;
доказывается юнит-тестами через `decode_record` по всем четырём
документированным id. `[hypothesis]`-метки из спеки наследуются и
здесь: финальный арбитр — USBPcap-захват (`g710-hidpp10-ids.md` §5,
сценарии 3-5).

Сопутствующее в зоне:

- `src/game_mode.rs`: `PREFIX`/`SUFFIX` из приватных стали `pub(crate)`
  с пометкой в док-комментариях (общие константы для энкодера и
  декодера).
- `src/lib.rs`: `mod encode`, реэкспорт `MIRROR_DISABLE_PAYLOAD`,
  `encode_backlight`, `encode_game_mode`, `encode_gkey_mapping`,
  `encode_leds_value`; шапка переформулирована (чтение = только
  декод, запись = только энкодер), контракт «никогда не пишем в
  устройство» не изменён — крейт по-прежнему чистый.
- `tests/replay.rs`: файловый `#![expect(clippy::expect_used, …)]` с
  указанием причины. Хелперы JSON-парсера — свободный код вне `#[test]`
  и не подпадают под `allow-expect-in-tests` из `.cargo/clippy.toml`;
  это ровно та форма, которую описывает `.agents/rules/rust.md`. Без
  неё `clippy --all-targets -D warnings` не проходит; дефект
  предсуществующий, проявился на прогоне гейта этой WP. Семантика
  файла не тронута.

## Чем проверено

- `cargo-msvc.cmd test -p gearport-legacy` — 43/43 юнит-теста и 3/3
  реплей, 0 провалов. Новые тесты (9): обратимость фрейма 9 (2 и 6
  клавиш), отказ на 8 записях и на пустом срезе, 13-байтный payload
  против `is_mirror_disabled`, обратимость фреймов 6/8/`0x0305` через
  `decode_record`, точные байты кадра игрового режима.
- `cargo-msvc.cmd clippy -p gearport-legacy --all-targets -- -D warnings`
  — 0 ошибок (проходят `pedantic`, `missing_docs`, `expect_used` в
  тестовом коде).
- `cargo-msvc.cmd fmt --check -p gearport-legacy` — файлы задачи
  (`encode.rs`, `lib.rs`, `game_mode.rs`) чистые; остаются два
  предсуществующих дрейфа rustfmt (локальный 1.101 против
  checked-in формата) в нетронутых `backlight.rs` и `events.rs` — тот
  же класс, что зафиксирован в 72h-D-w7; вне задачи, не тронут.

## Откат

`git revert` коммита `wave8: legacy-encode`: затрагивает только
`crates/gearport-legacy/**` и `docs/reports/72h-C-w9b.md`.