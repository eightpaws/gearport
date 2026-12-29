# Wave 46 / W7 — поиск ошибок: gearport-advice и CLI advice

Дата: 2026-12-29. Ветка: wave46/w7. Область: `crates/gearport-advice` (lib.rs, search.rs,
data.rs, validate.rs, data/*.json) и `crates/openlogi-cli/src/cmd/advice.rs`.
Код не менялся. Проверки: `cargo test -p gearport-advice` (19/19 pass), сборка и запуск
`gearport.exe advice ...` против пограничных запросов, HTTP-проверка URL-источников,
сверка команд из данных с реальным `--help` бинаря.

Итог: 11 находок (0 high, 5 medium, 6 low). Паника на пустом/невалидном JSON не найдено
(`serde_json::from_str` + `validate` возвращают `Result`; все шесть JSON-файлов валидны,
`matches` без дублей, `q` без дублей внутри файлов, слаги устройств уникальны).

---

## M1. `matched_devices` в JSON-выводе завышается при `--topic` (и при слово-поиске + теме)

- Severity: medium
- Файл: `crates/openlogi-cli/src/cmd/advice.rs:244` (`distinct_devices(&selections)`),
  строки 171-194 (формирование `selections`), 200-238 (фильтрация пунктов по теме).
- Суть: `matched_devices` вычисляется из файла-кандидата до применения `--topic`.
 .devices, у которых не остался ни один пункт, попадают в «Затронутые устройства»
  (поле документировано как «Затронутые устройства (слаг файла)»). Потребитель стабильного
  JSON-контракта (`schema_version: 2`) видит устройства, которых в `items` нет.
- Воспроизведение:
  - `gearport advice --topic snapshot --json` → `count: 1`, `matched_devices` = все 6
    слагов, хотя пункт только у `c310`.
  - `gearport advice кабел --topic battery --json` → `matched_devices` = ['common','g502x',
    'g710','c547','c310'], а `items` только у `c547` и `g502x`.
- Ожидание: `matched_devices` должен строиться по фактически выданным `items`
  (или по `selections`, у которых остался хотя бы один пункт).

## M2. `mic-c310.json` регистрирует в `matches` ключ `046d:081a`, который сам файл опровергает

- Severity: medium
- Файл: `crates/gearport-advice/data/mic-c310.json:5` (ключ `046d:081a`),
  строки 43-44 (ответ «Точно ли 046d:081a - это C310?» → «Нет: … гипотеза …
  не полагайтесь на поиск по нему как на истину. Точный USB-идентификатор C310 -
  046d:081b»).
- Суть: сам текст направления утверждает, что `046d:081a` не подтверждён и поиску не
  верит, но этот же ID зарегистрирован как ключ совпадения файла: `by_device`/`advice
  046d:081a` уверенно возвращает 20 пунктов `mic-c310`. Настоящий ID C310 (`046d:081b`)
  есть только в `c310.json:5`. Один и тот же физический C310 описан двумя файлами с
  разными USB-ID, один из которых файл сам объявляет ложным — противоречивая выдача.
- Воспроизведение: `gearport advice 046d:081a --json` → `count: 20`, `matched_devices:
  ["mic-c310"]`, при том что `mic-c310.json`	items[3] гласит «Нет… не полагайтесь».

## M3. g502x.json: внутри одного пункта — опасности «не разряжать Li-Po в ноль» и совет «калибровка полным циклом заряд/разряд»

- Severity: medium (safety/содержание)
- Файл: `crates/gearport-advice/data/g502x.json:102` (поле `a`) и `:109` (шаг
  «Калибровка: полный цикл заряд-разряд»).
- Суть: пункты «Как заменить и утилизировать батарею G502 X» одновременно содержат
  технику безопасности «Безопасность Li-Po: … не разряжать в ноль» и инструкцию
  «Калибровка - полный цикл заряд/разряд». Глубокий разряд Li-Po прямо вреден (и
  противоречит собственной строке безопасности); в одном ответе две взаимоисключающие
  рекомендации. Отдельно: `g502x.json` items[6] («…Калибровки и «оздоровления» в
  проекте нет») и items[8] («Калибровка: полный цикл…») расходятся по формулировкам.
- Воспроизведение: `gearport advice g502x --topic battery --json` → пункт
  «Как заменить и утилизировать батарею G502 X (пошагово)?»: в `answer` и `steps`
  одновременно «не разряжать в ноль» и «полный цикл заряд/разряд».

## M4. `g710.json`: в `matches` нет собственного USB-ID `046d:c24d`

- Severity: medium
- Файл: `crates/gearport-advice/data/g710.json:3-6` (`matches: ["g710","g710-plus"]`);
  тот же ID фигурирует в тексте самого файла (`:11`, `:109`) и в `gearport-legacy`
  (`PRODUCT_ID = 0xc24d`), и в уверенности `openlogi g710` про «046d:c24d».
- Суть: `by_device(base, "046d:c24d")` возвращает пусто — поиск по «своему»
  `vid:pid` срабатывает только через fallback подстроки/слов по тексту пунктов. Все
  остальные файлы (`c547`, `c310`, `mic-c310`, `g502x`) регистрируют свой `vid:pid` в
  `matches`; у `g710` — пропуск.
- Воспроизведение: `search::by_device(&load_all()?, "046d:c24d")` → пусто;
  `gearport advice 046d:c24d --json` находит `g710` (count 2) только случайно —
  через `by_words` по тексту ответов.

## M5. `common.json`: в `matches` — голый VID `046d`

- Severity: low
- Файл: `crates/gearport-advice/data/common.json:4-5` (`matches: ["common","046d"]`).
- Суть: документация `validate` говорит, что `matches` — «алиасы и `vid:pid`»
  (`crates/gearport-advice/src/validate.rs:31`, `:74`); `046d` — не идентификатор
  устройства, а вендорный префикс. Запрос `gearport advice 046d` возвращает только
  `common`, что вводит в заблуждение (пользователь ищет «любое Logitech-устройство»).
- Воспроизведение: `gearport advice 046d --json` → `count: 20`, `matched_devices:
  ["common"]`.

## M6. `is_key` допускает `_` и `/`, а сообщение об ошибке обещает только `[a-z0-9:-]`

- Severity: low
- Файл: `crates/gearport-advice/src/validate.rs:175-180` (реализация: разрешены
  `-`, `_`, `:`, `/`) vs `:113` (текст ошибки «нижний регистр, допустимы
  `[a-z0-9:-]`»).
- Суть: `is_key` допускает `_` и `/`, а сообщение об ошибке обещает только
  `[a-z0-9:-]`. Ключ `a_b/c:d` пройдёт валидацию, но текст отказа («нижний регистр,
  допустимы `[a-z0-9:-]`») введёт в заблуждение: по факту допустимы и `_`, `/`.
- Воспроизведение: код — сравнение `is_key` и `format!` на строке 113.

## M7. `g502x.json`: `046d:409f` в `matches` — это беспроводной PID (wpid), а не USB `vid:pid`

- Severity: low (данные/терминология)
- Файл: `crates/gearport-advice/data/g502x.json` (`matches: [..., "046d:409f"]`).
- Суть: `0x409f` — wpid G502 X LIGHTSPEED, задокументированный как `wpid`/`model_ids`
  (`docs/specs/devinfo-contract.md:139-140`); в реестре приёмников (`receiver.rs`)
  `0xc547` — USB-ID ресивера. `046d:409f` как «usb vid:pid» не существует; поиск по
  нему работает только как алиас. Если это намеренный алиас — стоит пометить в
  данных; если потребители трактуют `matches` как настоящие USB-ID — это ловушка.
- Воспроизведение: `find_receiver(0x046d, 0x409f)` → `None` (реестр);
  `docs/specs/devinfo-contract.md:139` «`wpid 0x409f`».

## M8. `--redact-serial` в `advice` — мёртвый флаг: вывод не меняется вообще

- Severity: low
- Файл: `crates/openlogi-cli/src/cmd/advice.rs:53-54` (объявление), `:63-65`
  (`private_suppressed`), `:148-255` (`advise`).
- Суть: `advice` не содержит приватных полей, и `--redact-serial` не меняет ни
  `items`, ни `private_suppressed` (он равен `!include_private`). Проверено:
  `gearport advice g710 --redact-serial` даёт байт-в-байт тот же вывод, что и
  `gearport advice g710`. Флаг существует «ради контракта» (см. комментарий 58-61),
  но тест `include_private_reveals_private_values` проверяет только булев флаг, а не
  реальную маскировку — расхождение обещания («заменил бы приватные значения») и
  поведения.
- Воспроизведение: `diff <(gearport advice g710 --redact-serial) <(gearport advice g710)`
  → пусто.

## M9. Две разные семантики поиска «advice»: библиотека (`by_substring`) против CLI (`by_words`)

- Severity: low (консистентность)
- Файлы: `crates/gearport-advice/src/search.rs:150-170` (`search`: бы_device →
  подстрока) vs `crates/openlogi-cli/src/cmd/advice.rs:180-193` (бы_device → все
  слова в одном пункте); потребитель GUI — `crates/openlogi-desktop/src/features/advice.rs:111`
  (`search::search`).
- Суть: много слово-запрос в GUI ищет подстроку целиком, CLI — «все слова в одном
  пункте». Один и тот же пользовательский запрос даёт разный результат в инспекторе
  и в терминале; в `search()` нет `by_words`-ветки, хотя CLI её считает основной.
- Воспроизведение: `search(&base, "сменить dpi")` → пусто (подстрока не найдена);
  `advise(&base, "сменить dpi")` → пункт g502x (тест
  `word_search_matches_items_containing_all_words`).

## M10. Косметика: ошибка «нет советов по ``» при пустом запросе и битый падеж в c547

- Severity: low (UX)
- Файлы: `crates/openlogi-cli/src/cmd/advice.rs:258-268` (`no_advice_error`:
  пустой `query` печатается как `` `` ``); `crates/gearport-advice/data/c547.json:192`
  («Заряжайте мышь кабелю USB-C» — падеж).
- Суть: `gearport advice --topic zzz` → «нет советов по `` по теме `zzz`» — пустые
  обратные кавычки; мелкая грамматическая ошибка в шаге совета.
- Воспроизведение: `gearport advice --topic zzz` → «…по `` по теме…».

## M11. `c310.json` инструктирует команды и флаги, которых нет в CLI

- Severity: medium (данные вводят в заблуждение)
- Файл: `crates/gearport-advice/data/c310.json:13,109` (`openlogi camera zoom 50`),
  `:36` (`--include-serial`), `:184` (`openlogi camera exposure <value>`).
- Суть: `camera` имеет лишь подкоманды `get`/`set` — `camera zoom 50` и
  `camera exposure 50` падают с `error: unrecognized subcommand`; верный синтаксис —
  `openlogi camera set zoom 50`. Флаг `--include-serial` у `devices`/`list` не
  существует (есть `--include-private`/`--redact-serial`):
  `error: unexpected argument '--include-serial' found`. Пользователь, следующий
  шагам совета, получит ошибку вместо результата.
- Воспроизведение: `openlogi camera zoom 50`, `openlogi camera exposure 50`,
  `openlogi devices --include-serial` — все три завершаются ошибкой.

---

## Проверено и НЕ является багом

- Паника на пустом/невалидном JSON: `load_all` возвращает `anyhow::Error`, без паник;
  `is_date` — слайсы `value[0..4]`/`[5..7]`/`[8..10]` защищены проверками байтов
  (`len==10`, `-` на позициях 4 и 7, все остальные — ASCII-цифры), паники о
  границах символов невозможна; `advice_file` — `Result`.
- Дубли: `matches` уникальны внутри файла (проверено `advice_matches_duplicate` +
  сид-скан всех файлов), кросс-файловых дублей ключей нет, дублей `q` внутри файлов
  нет (`no_duplicate_questions` pass), слаги устройств уникальны.
- `validate::is_date`: високосные/границы месяцев корректны (2100-02-29 отклоняется);
  тест `advice_rejects_bad_date` содержит `"2026/12/29"` (слэши), а не валидную
  `"2026-12-29"` — проверено байтовым дампом строки 263.
- Все пути в `source` (файлы репозитория) существуют.
- URL-источники: `logitech.com/assets/66193/…pdf`, `best-wireless-gaming-mouse`,
  `support.logi.com/…360023466433` — 200. `https://logitech.com/en-us/product/hd-webcam-c310`
  отвечает 502 из этой сети, но страница существует (подтверждено поиском) —
  вероятно, временная блокировка ботов, не дефект данных.
- Остальные команды/флаги, упомянутые в данных (`list`, `devices --json`,
  `battery health`, `receiver slots/pair/unpair`, `mic list/volume/mute`,
  `diag dpi/wheel/smartshift/legacy/mouse-buttons/onboard`, `api dpi/devices/reload/
  report-rate`, `g710 status/backup/leds/backlight/profile/remap --yes`,
  `guard status`, `snapshot --camera`, `backlight status`) — существуют;
  `mic list --json` действительно печатает `schema_version/count/private_suppressed/
  endpoints[]` с полями `name,id,default,volume_pct,muted,state`.
- Счётчики: `count == items.len()` во всех проверенных режимах; `MIN_ITEMS_PER_DEVICE
  = 20` гейт проходит (у `g502x` 21, у остальных 20).

## Итог

11 находок: 5 medium (M1-M4, M11), 6 low (M5-M10). Все воспроизводимы
командами из отчёта. Код не менялся; отчёт закоммичен как `wave46: bugs-advice`.