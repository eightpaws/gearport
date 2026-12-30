# Wave 46: ошибки `crates/gearport-legacy` и `gearport-agent-core/g710.rs`

Дата: 29.12.2026. Ветка: `wave46/w4`. Скоуп: поиск ошибок (не фичи), код не
менялся, только отчёт. Проверка гипотез - запускам существующий тест-прогон
(`D:\work\gearport\cargo-msvc.cmd`) и альфа-пробу `g710probe`
(отдельная временная директория, вне репозитория), скомпилированную против кода
`gearport-legacy` в этом ворктри.

## Вердикт

Найдена одна реальная ошибка (High). Остальные области из ТЗ (длины/смещения
кадров `0x0305`/`0x0319`/`0x0311`, переполнения `u16`/сдвиги, неверный отказ
`UnconfirmedDevice`, гонки writer/session) проверены и не подтвердились; детали
в разделе "Проверено и не подтвердилось".

## Находка 1 (High): `decode_gkey_mapping` - переполнение `u8` в `key + 1`

**Файл:строка**: `crates/gearport-legacy/src/mapping.rs:71` (страж - строка 65).

**Суть**: `decode_gkey_mapping` декодирует feature-9 таблицу как последовательность
2-байтных записей, вычисляя ключ каждой записи как `key + 1`, где `key` - это
`u8::try_from(index)` (строка 65). Страж на строке 65 отклоняет только `index >= 256`
(через `u8::try_from`), но пропускает `index == 255`. При `index == 255` выражение
`key + 1 = 256` переполняет `u8`:

- **Debug-сборка**: паника `attempt to add with overflow` на `mapping.rs:71:22`.
  Это прямое нарушение контракта крипта (`error.rs:7-11`: "a malformed payload
  always produces a `LegacyError`, never a panic"). Страж должен был отклонить
  `index == 255` (или ограничить число записей `GKEY_COUNT` до цикла), но делает
  это на единицу позже.
- **Release-сборка**: `overflow-checks` выключены, поэтому `255u8 + 1u8` молча
  заворачивается в `0`. Декодер возвращает таблицу из 256 записей с
  `key = 0` на последней записи, что нарушает документированный инвариант
  `GKeyMapping::key` ("1..=6", `mapping.rs:28-30`).

**Достижимость** (два пути, паника - в обоих):

1. **CLI**: `g710 remap` (`crates/gearport-cli/src/cmd/g710.rs:150`) вызывает
   `remap_table_from_usages(&usages)` до открытия устройства (`report()` на
   строке 152). `ConfirmArgs.usages: Vec<String>` не ограничен по длине, и
   `parse_hex16` не проверяет количество. Команда `g710 remap --yes <256 usages>`
   вызывает панику в debug-сборке до всякого обращения к устройству.
2. **Агент/IPC**: `G710Request::Remap { usages, confirm }`
   (`crates/gearport-agent-core/src/g710.rs:82-86`) вызывает
   `remap_table_from_usages(&usages)` в `write_gate` без валидации длины, хотя
   IPC-контракт (`crates/gearport-ipc/src/ipc.rs:1428-1431`) документирует
   "at most six". Паника возникает внутри `spawn_blocking`
   (`crates/gearport-agent/src/server.rs:619`), поэтому процесс агента
   выживает (JoinError -> "G710+ task failed" ответ), но запрос получает
   неверный класс ошибки вместо чистого отказа.

**Влияние на устройство**: ограничено. В release-сборке декодированная таблица
содержит `key = 0`, но `WritePlan::new`/`encode_gkey_mapping`
(`crates/gearport-legacy/src/encode.rs:57`) отклоняет любую таблицу > `GKEY_COUNT`
(6) записей, так что испорченные байты не достигают устройства. Реальные
последствия - паника в debug-сборке (CLI падает, агент отдаёт неверный класс
ошибки) и молчаливое нарушение инварианта ключа в релизе.

**Воспроизведение** (подтверждено альфа-пробой `g710probe`):

```text
# Debug: паника
decode_gkey_mapping(&vec![0u8; 512])            -> PANIC mapping.rs:71:22
remap_table_from_usages(&vec![0x003a; 256])     -> PANIC mapping.rs:71:22
decode_record(9, &vec![0u8; 512])               -> PANIC mapping.rs:71:22

# Release: молчаливое заворачивание
decode_gkey_mapping(&vec![0u8; 512])            -> Ok, 256 entries, last.key=0
remap_table_from_usages(&vec![0x003a; 256])     -> Ok, 256, last.key=0

# CLI (debug, без устройства - паника до открытия устройства):
gearport g710 remap --yes <256 аргументов>      -> PANIC
```

**Направление исправления** (для отчёта, не применяется здесь): либо
`key.checked_add(1).ok_or(BadLength{...})`, либо ограничить `payload.len()`
до `GKEY_COUNT * MAPPING_ENTRY_LEN` перед циклом - это согласуется со стражем
`encode_gkey_mapping` на `encode.rs:57`.

## Проверено и не подтвердилось

| Область (из ТЗ) | Итог |
|---|---|
| Длина/смещение кадра `0x0305` (game mode) | `decode_game_mode` (`game_mode.rs:51-77`) проверяет длину (7 или 8) до индексации `payload[1]`, `payload[0]`, `payload[2]`, `payload[3..7]`, `payload[7]`; раунд-трип `encode -> decode` точен; 7-байтная и 8-байтная формы приняты. Ошибок нет. `0x0305` - проектное обозначение game-mode кадра ( константа `REPORT_ID_GAME_MODE = 5`, само-фрейминг с первым байтом `0x05`). |
| `0x0319` / `0x0311` | Эти ID не встречаются в репозитории (поиск `0x0319`, `0x0311`, `0319`, `0311` по `crates/` и `docs/` пуст). Единственный документированный ID кадра - `0x0305` (`docs/specs/g710-protocol.md`, `docs/reports/0.1.0-g710-game-mode.md`). Вероятно, ТЗ ссылается на ID из другой спецификации; в этом крипте их нет - проверять нечего. |
| Переполнение `u16` / сдвиги | `usage: u16` читается через `from_le_bytes`, без сдвига; `decode_leds` (`led.rs:30-36`) использует `value >> 4` (у `u8` результат всегда 0..=0x0f); `leds_intent` (`crates/gearport-agent-core/src/g710.rs:120-126`) отклоняет `bits > 0x0f` до `bits << 4`; `encode_leds_value` (`encode.rs:80-82`) маскирует `& 0x0f` перед `<< LED_REPORT_SHIFT`; `profile_nibble` (`control.rs:617-624`) валидирует `layer` в `1..=3`, так что `0x01u8 << (layer - 1)` и `value << 4` не выходят за `u8`. Переполнений нет. |
| Неверный отказ `UnconfirmedDevice` | `parse_frame` (`legacy/mod.rs:358-370`) корректно отклоняет не-G600 с `UnconfirmedDevice`; тесты `detect` (`legacy/mod.rs:421-430, 562-605`) подтверждают, что только G600-коллекция детектится. Ошибок нет. |
| Неверный encode/decode roundtrip | `decode_gkey_mapping` принимает > 6 записей, а `encode_gkey_mapping` отклоняет > 6 - это документированная асимметрия ("encoder ships, decoder accepts", `g710-protocol.md` E3), а не ошибка. Единственное реальное нарушение - заворачивание `key = 0` в релизе (Находка 1). |
| Гонки writer/session | `SimulatedDevice`, `G710Session`, `BacklightCache` - однопоточные, `&mut`/владельческие, без разделяемого мутабельного состояния; `run_g710` использует отдельный `spawn_blocking` на запрос без общего устройства. `verify_readback` (`control.rs:417-456`) - чистый вердикт без общих файлов. Конкуренции нет. |

## Что запущено

- `g710probe` (альфа-проба, `%TEMP%\g710probe`, вне репозитория), собранный через
  `D:\work\gearport\cargo-msvc.cmd` в `debug` и `release` против кода
  `gearport-legacy` этого ворктри. Выводы выше - из его фактического запуска.
- P.S. `cargo test -p gearport-legacy` не обязателен для Находки 1 (она уже
  воспроизведена альфа-пробой); существующие тесты крипта не покрывают
  256-записную таблицу, поэтому паника не поймана CI.

## Состояние ворктри

`git status` чист до записи этого отчёта. Код не менялся. Коммит:
`wave46: bugs-legacy` (только этот отчёт).