# WP5 (72h-E-w3b): режим сборки фикстуры в usbpcap_g710_parse.py

- Ветка `wave15/w3`, worktree `D:\work\gearport-wt\w3`.
- Сборка и Rust-тесты: `D:\work\gearport\cargo-msvc.cmd`; Python-тесты -
  системный `python` (3.14.9), как в 72h-E-w4c.
- Артефакты: `tools/usbpcap_g710_parse.py` (режим `--fixture`),
  `tools/tests/test_usbpcap_g710_parse.py` (22 новых теста),
  `docs/reports/72h-E-w3b.md` (этот отчёт).
- Основание: `docs/specs/g710-usbpcap-plan.md`, `g710-protocol.md` § 3-6,
  `g710-hidpp10-ids.md` § 2, 5; контракты - `g710_replay.rs` и
  `tools/differential_runner.py` (`load_raw_records`).
- Дата: 28.12.2026.

## 1. Что сделано

`tools/usbpcap_g710_parse.py` расширен режимом сборки
`fixtures/raw-hid/g710-001/records.json` (schema 1) из USBPcap-захвата:

- `--fixture PATH`: собирает документ `records.json` из DUT-пакетов
  захвата и записывает в PATH; по умолчанию выход всё так же
  markdown/JSON, поведение без `--fixture` не изменилось.
- `--force`: без него существующий файл не перезаписывается (код 2) -
  закоммиченную фикстуру `g710-001` нельзя затирать молча.
- `expect_for_report()` выводит `expect`-тип по payload, в точности
  по контракту QA-реплея (`g710_replay.rs`):
  - репорт 3: `g-key`/`m-key`/`record-start` по коду (0x01-0x06,
    0x11-0x13, 0x21);
  - репорт 5: `game-mode` по байту состояния; payload - полный
    7-байтовый кадр `05 [mode] 19 49 51 ff ff` (в QA `0x05` - и
    идентификатор репорта, и первый байт кадра, для INT в
    `classify_package` это тоже самый полный payload);
  - репорт 6: `leds` (`value >> 4`), репорт 8: `backlight`;
  - репорт 9: 12 байт - `gkey-mapping` (6 x LE u16), 13 нулей -
    `mirror-disabled`; 12 нулей - валидный маппинг (как в
    `mapping.rs`), а не зеркало Off.
- Шаги собираются из INT-репортов DUT (адрес - `--device` или
  дескриптор 0x12/0x01) и из CTRL-данных фич 0x0306/0x0308/0x0309
  (та же эвристика поиска wValue, что в `classify_package`);
  репорты 1/2 (NKRO/Consumer) справочно и пропускаются.
- Неизвестный код, длина или репорт - `FixtureBuildError`
  (код 3), а не молчаливый пропуск; пустой результат - тоже ошибка.
- `FIXTURE_SPECIMEN = "g710-001"` - единственная точка
  идентичности фикстуры; документ содержит `source` с именем
  файла захвата и `note` о [гипотеза]-статусе правил.

Тесты (`tools/tests/test_usbpcap_g710_parse.py`, синтетический pcap
в tempfile):

- `TestExpectForReport` (8): все ветки `expect_for_report`, включая
  ошибки и 12-нулевой маппинг;
- `TestFixtureBuild` (6): полный захват (дескриптор + G1 + M2 +
  игровой режим + NKRO + чужое устройство + фичи 6/8/9/9), порядок
  и payload'ы Шагов, явный адрес, ошибки (нет дескриптора, пустой
  DUT, неизвестный INT-репорт, битый кадр 0x0305);
- `TestFixtureInterop` (1): сгенерированный документ читается
  `differential_runner.load_raw_records` (специально проверено, что
  `specimen`/`cases`/шаги валидны для контракта);
- `TestFixtureCli` (3): `--fixture` пишет файл (код 0, 7 шагов),
  без `--force` существующий файл не затирается (код 2, контент не
  изменился), ошибка сборки - код 3.

Контракт `g710_replay.rs` (4 кейса, 19 шагов, имена кейсов) не
затронут: закоммиченная фикстура не менялась и остаётся источником;
`--fixture` - инструмент для реального захвата, а не регенератор
этого файла.

## 2. Чем проверено

- `python tools/tests/test_usbpcap_g710_parse.py` - 52/52 OK
  (30 старых + 22 новых);
- регрессия: `test_differential_runner.py` (27), `test_migrate_plan.py`
  (17), `test_sandbox_apply.py` (22) - OK;
- `D:\work\gearport\cargo-msvc.cmd test -p gearport-qa --test
  g710_replay` - 2/2 OK: фикстура в репозитории по-прежнему
  валидна для Rust-реплея;
- payload-соглашения сверены построчно с `record.rs`, `game_mode.rs`,
  `mapping.rs` (в т.ч. 12-нулевая граница) и с эвристикой wValue в
  `classify_package`.

## 3. Ограничения

- Все правила декода - [гипотеза] до живого захвата; сгенерированный
  документ не должен попадать в фикстуры без ревью (`--fixture`
  пишет в путь пользователя, предупреждение в stderr).
- Данные фич берутся из CTRL-пакетов эвристикой поиска wValue - как
  в существующем `classify_package`; для захвата без `--inject-descriptors`
  адрес DUT не определяется и сборка падает с понятной ошибкой.