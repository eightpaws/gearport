# 0.1.0: каркас поддержки LGS-устройств помимо G710+ (G110, G500, G600, G602, G700)

Статус: **спецификация 0.1.0 (расширена волной 37: парсеры; волна 38:
`LegacyDevice::from_id`/`documented_frame_rules`/`hypothesis` +
`hypothesis`-строки в фикстуре, сверка фикстура-код в QA-стенде;
волна 39: `detect()` - запрос к `LegacyDevice::ALL`/`identity()` вместо
жёсткого G600-ветвления, матричные тесты detect/decode/refuse в
`gearport-legacy` и QA-стенде `legacy_matrix.rs`;
волна 40: типизированное досье доказательств
`LegacyDevice::evidence()` - `facts`/`hypothesis`/`requires` на каждый
из пяти устройств, `evidence_facts` в фикстуре и кросс-стенд
`fixture_evidence.rs`)**, дата
29.12.2026. Каркас создан в ветке `wave36/w7`, worktree
`D:\work\gearport-wt\w7`; парсеры добавлены в ветке `wave37/w5`,
worktree `D:\work\gearport-wt\w5` (отчёт:
`docs/reports/0.1.0-legacy-parsers.md`). Код каркаса:
`crates/gearport-legacy/src/legacy/` (модуль + `g600.rs`); фикстура:
`fixtures/raw-hid/legacy-0.1.0/records.json`; тесты:
`crates/gearport-qa/tests/legacy_skeleton.rs`,
`crates/gearport-qa/tests/legacy_matrix.rs`,
`crates/gearport-legacy/tests/fixture_parsers.rs`,
`crates/gearport-legacy/tests/fixture_evidence.rs` + `#[cfg(test)]` в
`legacy/`.

Правило волны: **данных протокола нет - не выдумываем байты**. Всё,
чего нет в репозитории, помечено `[hypothesis]` или `no-data`; фикстура
и код не содержат ни одного неподтверждённого байта.

## 1. Что уже подтверждено в репозитории

| Устройство | Идентичность | Репорты | источник |
|---|---|---|---|
| G600 (046d:c24a) | `matches_g600(vendor, pid=0xc24a, usage_page=0xff80, usage_id=0x0080)` | `0xf0` (активный профиль + слот DPI), `0xf3`–`0xf5` (три onboard-профиля по 154 байта) | `gearport-device-registry/src/g600.rs` (перевод libratbag `driver-logitech-g600.c`) |
| G602 (комплект) | только ресивер `046d:c537` (Nano, Unifying) + wpid `0x402c`, отказывающий на `getSensorDpiList` (`InvalidArgument`) - наблюдение, не идентичность коллекции | нет | `gearport-device-registry/src/receiver.rs`, `gearport-device/src/write/dpi.rs` |
| G700/G700n | нет записи | нет | `docs/specs/legacy-devices.md` §2.1: «[гипотеза] требовал бы отдельный зонд»; наблюдение: G700-серия отвечает на HID++ 2.0 protocol ping (sub id `0x00`) ошибкой HID++ 1.0 `invalid-sub-id` - `gearport-device/src/inventory/tests/cache.rs` |
| G110, G500 | нет записи | нет | не упоминаются нигде, кроме этого каркаса |

Единственный источник ID в репозитории - `gearport-device-registry`
(правило `legacy-devices.md` §5: «не создавать второй список ID»).
Каркас `gearport-legacy::legacy::detect` делегирует G600 в
`g600::matches_g600` и не дублирует список.

## 2. Модуль `legacy/` (что делает и чего не делает)

- `LegacyDevice` - исчерпывающий enum пяти устройств с `id()`/`name()`
  и `confirmed()` (подтверждённый протокол есть только у G600);
- `detect(vendor, pid, usage_page, usage_id) -> Option<LegacyDevice>`:
  запрос к `LegacyDevice::ALL`/`identity()` - подтверждает **только G600**
  (реестровая коллекция), G110/G500/G602/G700 - всегда `None`:
  неопознанное устройство не выдаётся за известное. Тесты
  `detect_refuses_every_identity_the_repository_does_not_list`
  и `legacy_matrix::each_fixture_identity_detects_as_its_own_device`
  проверяют это на матрице документированных USB-идентичностей;
- `parse_frame(device, report_id, payload) -> DecodedFrame` - парсер
  первого уровня: G600 декодирует, все неподтверждённые устройства
  **отказывают** с `LegacyError::UnconfirmedDevice` (отказ вместо
  выдуманного декодирования). Полнота решения по всему 8-битному
  пространству report id и точность длины профиля проверены тестами
  `the_g600_report_id_space_is_decided_exactly` и
  `profile_frames_are_length_exact`;
- `legacy::g600` - типизированный декодер G600: `G600ReportId`
  (`0xf0`, `0xf3`-`0xf5`, отказ на неизвестный id), `G600Frame`
  (профиль ровно 154 байта, иначе `BadLength`), `G600_FRAME_RULES`
  (построены из `G600ReportId`, без дублирования);
- `g602_receiver_registered()` / `g602_receiver()` - проверка, что
  `0xc537` есть в таблице ресиверов (единственное «подтверждённое»
  про G602);
- `LegacyDevice::from_id()` - обратный разбор id; неизвестный id -
  `None`;
- `LegacyDevice::documented_frame_rules()` - документированные правила
  кадра устройства (у G110/G500/G602/G700 пусто - типизированное
  «нет доказательств»);
- `LegacyDevice::hypothesis()` - `[hypothesis]`-заметка того, что
  должно быть подтверждено, чтобы устройство переместилось в
  «подтверждённые»; у G600 - `None` (подтверждён).

Чего каркас **не** делает намеренно: не читает и не пишет устройства
(живого канала нет, как и для G710+), не хранит состояния, не выводит
`kind`-вердикт в индекс/инспектор (правило `gearport-device/AGENTS.md`).

## 3. Фикстура `fixtures/raw-hid/legacy-0.1.0/records.json`

Один specimen на пять записей. У каждой записи: `id`, `name`,
`evidence` (`confirmed-registry` | `receiver-only` | `no-data`),
`identity` (null, кроме G600), `frame_rules` (пусто, кроме G600),
`hypothesis` (для неподтверждённых: точная строка `LegacyDevice::hypothesis()`,
сверяется QA-тестом `fixture_hypothesis_notes_agree_with_the_code`),
`note` с явной пометкой `[hypothesis]`, где данных нет. Фикстура не
содержит `cases`/`steps`: между ними нет разница - записанных репортов
нет, а выдуманные репорты повторили бы ошибку, которую спека гласит
нельзя. Тест `only_g600_carries_identity_and_frame_rules` в QA-стенде
гарантирует, что неподтверждённые записи не обзавелись identity.

## 4. Что нужно, чтобы превратить каркас в поддержку

1. **G600 - чтение профилей/DPI**: USBPcap/реестровый захват репортов
   `0xf0`, `0xf3`-`0xf5` (по образцу `g710-usbpcap-plan.md`), затем
   декодер содержимого по захваченным байтам. Приоритет P2
   (`legacy-devices.md` §4).
2. **G700/G602**: зонд + запись в `gearport-device-registry` только
   после подтверждения на живом устройстве.
3. **G110/G500**: сначала проверка существования в LGS,
   потом то же. Вероятно, останутся в `legacy-devices.md` §5 «не трогать».

## 5. Границы волны

- Не расширять `gearport-device-registry` в этой волне: это флагманская
  зона реестра, изменения - отдельный PR с верификацией.
- Не трогать `gearport-qa` сверх нового тест-файла; существующие
  `g710_replay`/`fixture_manifests` не меняются.
- G600-реестровые константы не дублируются: `legacy.rs` импортирует их
  из `gearport-device-registry`.

## 6. Досье доказательств (волна 40)

`LegacyDevice::evidence()` возвращает `DeviceEvidence` - типизированное
досье на каждое из пяти устройств:

- `facts` - наблюдения с указанием файла-источника (`EvidenceFact {
  statement, source }`). Факт - описание наблюдения, а не подтверждение:
  он ничего не декодирует. `G110`/`G500` - пустой список (в репозитории
  нечего наблюдать); `G602` - ресивер `046d:c537` + wpid `0x402c`,
  отказывающий на `getSensorDpiList`; `G700` - наблюдение HID++ 1.0
  (ответ на protocol ping); `G600` - реестровая идентичность и
  документированные report id.
- `hypothesis` - та же `[hypothesis]`-строка, что и раньше
  (`LegacyDevice::hypothesis()`), дублируется в досье для полноты.
- `requires` - что нужно, чтобы устройство переехало из «нет данных» в
  «подтверждено» (захват/зонд/запись в реестр).
- `confirmed` - **только** зеркало `LegacyDevice::confirmed()` (единственный
  G600). Досье никогда не повышает статус: `parse_frame` по-прежнему
  отказывает `UnconfirmedDevice` всем не-G600.

Досье закреплено тестами: `fixture_evidence.rs` (кросс-сверка фикстура ↔
`evidence()` по каждому устройству, проверка существования источников и
отсутствие повышения статуса), `#[cfg(test)]` в `legacy/mod.rs` (соответствие
вердикта, пустота G110/G500, источники G602/G700). Фикстура
`records.json` обзавелась полем `evidence_facts` - наблюдения с путями
источников, но ни одного нового байта протокола.