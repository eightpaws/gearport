# WP5 (72h-E-w6b): USBPcap-парсер G710+ - фиксы парсера + расширенные тесты

- Ветка `wave12/w6`, worktree `D:\work\gearport-wt\w6`.
- Rust-код не менялся: `D:\work\gearport\cargo-msvc.cmd` не потребовался;
  тесты Python запущены системным `python` (3.14.9).
- Артефакты: `tools/usbpcap_g710_parse.py` (фиксы),
  `tools/tests/test_usbpcap_g710_parse.py` (расширение),
  `docs/reports/72h-E-w6b.md` (этот отчёт).
- Основание: `docs/specs/g710-usbpcap-plan.md` (WP5), формат USBPcap
  (desowin.org, DLT 249), `g710-hidpp10-ids.md` § 2, `g710-protocol.md` § 3-6.
- Дата: 28.12.2026.

## 1. Найденные ошибки парсера (исправлены)

1. **BE-файл: поля глобального заголовка читались как LE.**
   `parse_global_header` определял `endian` по магическому числу, но сам
   блок `version/thiszone/sigfigs/snaplen/network` всегда распаковывал
   `<HHiIII`. Для валидного BE-захвата (магия `a1b2c3d4` в BE-представлении)
   `network` читалось байт-перевёрнутым (249 LE = `f9 00 00 00`, как BE -
   `0xf9000000 != 249`) и файл ложно отбрасывался как «не USBPcap».
   Фикс: распаковка заголовка endianness-структурой, выбранной по `endian`
   (`>HHiIII` / `<HHiIII`).
2. **BE-файл: record-заголовки читались как LE.**
   `iter_packets` жёстко использовал `RECORD_STRUCT = <IIII` для
   16-байтного record-header; в BE-файле `incl_len/orig_len` читаются
   мусорно - итерация ломается или молча обрывается. Фикс: та же
   `endian`-структа `<IIII`/`>IIII`, выбранная из заголовка.
3. **Тест `test_be_detected` маскировал баг №1**: он подменял только
   магическое число, оставляя LE-поля, и проверял лишь `meta["endian"]`.
   Переписан на реалистичный BE-файл (полностью BE-заголовок) с
   проверкой version/snaplen/network.

Декод-таблицы (репорт 3, 0x0305, фичи 6/8/9) - без изменений: сверены
в 72h-E-w4c с `crates/gearport-legacy/src/events.rs` и `game_mode.rs`.

## 2. Что добавлено в тесты (30 -> 34)

- `test_be_detected` - переписан: BE-магия + BE-поля, проверка
  `version == (2, 0)`, `snaplen == 1500`, `network == 249`.
- `test_be_nano_detected` - BE + нс-магия.
- `test_short_file_raises` - файл короче 24 Б -> `PcapTruncatedError`.
- `test_be_capture_roundtrip` - полный BE-захват (дескриптор + репорт 3):
  `iter_packets` + `extract_reports` через BE-заголовок и BE-рекорды.
- `test_nano_scale` - масштабирование времени: мкс (`1000.5` с) против
  нс (`1000.0005` с) на одинаковых числах.
- Билдер `build_pcap(endian=...)` поддерживает BE-файлы целиком.

Синтетический pcap строится в `tools/tests/` (те же нобилдеры:
`usbpcap_packet`, `build_pcap`) и пишется в `tempfile` - вне реальных
захватов, как и в w4c.

## 3. Чем проверено

- `python tools/tests/test_usbpcap_g710_parse.py -v` - 34/34 OK.
- Регрессия: `test_differential_runner.py`, `test_migrate_plan.py`,
  `test_sandbox_apply.py` - OK.
- Rust-дерево не менялось, компиляция не требовалась.

## 4. Остатки / ограничения

- Правила декода по-прежнему [гипотеза] до живого захвата; парсер
  утилитный, на живые устройства не влияет.
- Если появится настоящий BE-захват - проверить на нём; синтетика
  покрывает оба порядка байт.