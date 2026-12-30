# Ревью смерженного wave44 (optionsplus-synthetic, linux-cross-check, arm64-check, review wave43, advice-cli-polish, ui-light-keypad-inspector, docs-english-polish, gates-0.1.0)

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w3`,
ветка `wave45/w3`, хед `8f9c3e54` (merge wave44: wave44/w6).
База ревью: `2fd8d1a1` (хед wave43) .. `8f9c3e54` - 16 коммитов,
43 файла, +2100/-92. Код волны: `crates/gearport-cli/src/cmd/advice.rs`
(+381/-69), `crates/gearport-advice/src/search.rs` (+101/-2),
`crates/gearport-desktop/src/features/inspector.rs` (+183/-13),
`crates/gearport-desktop/Cargo.toml` (+4), 24 x
`crates/gearport-ui/locales/*.toml` (+8 x 24),
`crates/gearport-migrate/tests/options_plus_fixture.rs` (+211),
фикстуры `tests/fixtures/optionsplus/` (+44), `Cargo.lock` (+1).
Сборка и тесты - только `D:\work\gearport\cargo-msvc.cmd`
(`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`, VsDevCmd amd64).
Код не менялся; файлы вне зоны не тронуты.

## 1. Вердикт

Критических дефектов в коде волны 44 нет: паник в продуктовом коде
не найдено, все тесты зелёные на хеде волны, гейты (fmt, clippy)
на хеде волны чистые (перепроверено самостоятельно, см. §4).
Локальные каталоги полны (24/24, parity-тест зелёный).

Новые ложные утверждения и ошибочные JSON-пола нашлись в
документации и в контракте `advice --json` (H-1..H-3, M-1),
все - документационно-контрактного слоя, все воспроизводимы.

## 2. Находки

### H-1. README-GEARPORT.md §"0.1.0 - состояние команд": «волна 44:
код не менялся» и «Отдельного флага `--topic` нет» - ложь на хеде
этой же волны

`README-GEARPORT.md:90`: «0.1.0 - документационная волна (волна 44):
код не менялся». `README-GEARPORT.md:104`: «Отдельного флага
`--topic` нет». При этом та же волна смержила:

- `d87331ab` (advice-cli-polish): `advice.rs` +381 - флаг
  `--topic` (`cmd/advice.rs:42-43`), слово-поиск, `SCHEMA_VERSION`
  1 -> 2, переименование `q`/`a` -> `question`/`answer`, новые
  поля `query`/`matched_devices`/`topic_filter`;
- `7b421a8b` (ui-light-keypad-inspector): `inspector.rs` +183
  (`category::detect`, строки «Категория/Семейство/Подтверждение»),
  `gearport-desktop/Cargo.toml` (+`gearport-device-registry`),
  24 локали (+8 ключей).

Утверждение «код не менялся» - правда только для одной ветки волны
(w7, `0.1.0-progress.md:5-7`: «Зона волны: только документация»), но
в README она возведена в ранг характеристики всей волны 44 и
противоречит коду, который эта волна и смержила. Сопоставьте с
`0.1.0-advice-cli.md:7-9`: «Затронуты только два файла зоны: ...
advice.rs (переписан) и search.rs». Для читателя README это ложь
о состоянии ветки; исправление - переписать §«0.1.0 - состояние
команд» под хед волны (или явно пометить, что раздел описывает
срез на `2e521ac5`, как уже сделано для сверки).

### H-2. docs/USAGE.md и docs/CONFIGURATION.md описывают
несуществующий контракт `advice --json` (ошибка CLI/JSON)

`docs/USAGE.md:41-46`: «QUERY - ... a substring; ... there is no
separate `--topic` flag. `--json` emits a stable document whose
`items[]` carry `device`, `matches`, `topic`, `q`, `a`, ...».
`docs/CONFIGURATION.md:864-867`: «... there is no separate
`--topic` flag». На хеде волны флаг `--topic` существует
(`cmd/advice.rs:42-43`), а `items[]` несут `question`/`answer`
(`cmd/advice.rs:85-87`), на верхнем уровне - `query`,
`matched_devices`, `topic_filter`, `schema_version: 2`
(`cmd/advice.rs:103-118`, проверено прогоном: `advice g710 --json`
-> `{"schema_version": 2, "query": "g710", "matched_devices":
["g710"], "topic_filter": null, "items": [{... "question": ...,
"answer": ...}]}`). Корень: `e68d4622` (docs-english-polish) описал
контракт на базе `2e521ac5`, `d87331ab` (advice-cli-polish) сменил
контракт в той же волне позже, пост-merge синхронизации docs не
было. Потребитель, пишущий парсер по USAGE.md, сломается на
первом же запуске.

### H-3. CHANGELOG.md: утверждение тега `0.1.0` не исправлено
волной 44, хотя волна 43 его пометила ( H-1 `wave43-review.md`)

`CHANGELOG.md:72-73`: «Тег `0.1.0` создан локально на финальном
хеде `821c60fa`». Факт (`git cat-file -p 0.1.0`): объект
`2e521ac5b0d4f5b95d63de8530788b0387a55713`, тэггер
`Anton 2026-12-29 14:59:27 +0300`, сообщение «Gearport 0.1.0 alpha
final: ...». `wave43-review.md:91-115` ( H-1) потребовал
«исправить тексты под фактический (2e521ac5) или пересоздать тег»;
волна 44 исправила только `README-GEARPORT.md` (теперь: «тег -
аннотированный, указывает на `2e521ac5»»), а `CHANGELOG.md` не
трогала вообще - `git log 2fd8d1a1..8f9c3e54 -- CHANGELOG.md`
пуст. Ложное утверждение живёт в changelogе и переживает волну,
которой должно было быть закрыто.

### M-1. `matched_devices` в `advice --json` перечисляет файлы-
кандидаты, а не затронутые устройства (ошибка JSON-контракта)

`cmd/advice.rs:244` (`distinct_devices(&selections)`) строит поле
из всех файлов-кандидатов до фильтрации пунктов по теме.
Воспроизведение на бинарнике хеда волны:

```
gearport advice --topic smartshift --json
-> "matched_devices": ["common","g502x","g710","c547","c310","mic-c310"],
   "count": 1, "items": [ { "device": "g502x", ... } ]
```

Документ `cmd/advice.rs:110-111` обещает «Затронутые устройства
(слаг файла), без дублей»; фактически пять из шести слагаемых не
внесли ни одного пункта. Потребитель, читающий `matched_devices`,
переоценивает охват выдачи. Починка: строить поле из `items`
(уникальные `device`), а не из `selections`. Для `--topic battery`
(есть во всех шести файлах) расхождение не проявляется - поэтому
живой прогон в `0.1.0-advice-cli.md:117` («6 устройств с темой
Battery») его и не заметил.

### M-2. CHANGELOG.md не содержит записи о контрактных изменениях
волны 44

Смена `SCHEMA_VERSION` 1 -> 2, новый флаг `--topic`, слово-поиск,
строки семейства в инспекторе, новая зависимость
`gearport-device-registry` в `gearport-desktop` - ни одного
упоминания в `CHANGELOG.md` (см. H-3: файл не трогали). Следующий
релиз-нотс будет неполным; для `0.1.0` это сделано
(«Тег 0.1.0...»), для волны 44 - нет.

### M-3. Гейты волны - на хеде волны не прогонялись целиком

`300063f9` (gates-0.1.0, 15:05:51) зафиксировал fmt/clippy семи
крейтов на старте волны; `d87331ab` (advice-cli-polish) вошёл в
15:19:47, `7b421a8b` (w6) смержен последним. Итого: ни один
отчёт волны не покрывает финальный хед целиком - clippy для
`gearport-cli`/`gearport-advice` был в `0.1.0-advice-cli.md:103-104`,
для `gearport-desktop` - `check` в `0.1.0-ui-light-keypad.md:60`,
но не `clippy`. В этом ревью хед прогнан заново ( см. §4):
зелёный, но сама волна зелёный хед не оставила.

### L-1. Текст ошибки пустого запроса

`cmd/advice.rs:258-266` (`no_advice_error`): при `query == None`
выводит «нет советов по `` по теме `X`» - пустые кавычки и двойное
«по». Косметика, но видна в каждом прогоне без запроса.

### L-2. Опечатка в док-тексте

`cmd/advice.rs:71`: «( увидеть, чем и по какой теме выдача)» -
лишний пробел после скобки.

### L-3. `ru.toml`: `category_keypad = "Клавиатура"`

`crates/gearport-ui/locales/ru.toml:1139`: «Клавиатура» для
Keypad - в русском UI Logitech «клавиатура» читается как primary
keyboard; для numpad-семейства уместнее «Цифровая панель» /
«Дополнительная клавиатура». Остальные 23 локали получили
английские строки - это задокументировано в
`0.1.0-ui-light-keypad.md:40-41` («остальные локали заполнены
английским, Crowdin дополнит позже»), parity-тест зелёный,
так что багом не является; maxLength-ключ `kind = "Клавиатура"`
в той же таблице - предсуществующая практика файла.

## 3. Проверка утверждений волны (выборочно, всё воспроизведено)

- Тег `0.1.0` -> `2e521ac5` (аннотированный, 1798545567,
  «Gearport 0.1.0 alpha final: ...») - `git cat-file -p`: сходится
  с `0.1.0-progress.md:13-22` и `README-GEARPORT.md:57-62`.
- Реестр тегов: 83 всего, 79 `v*` - `git tag -l | wc -l`:
  сходится.
-Live-утверждения `0.1.0-advice-cli.md:108-121` на
  `target/debug/gearport.exe` хеда волны: `advice g710 --json` ->
  `schema_version: 2`, `count: 20`, `matched_devices: ["g710"]`,
  `topic_filter: null`, ключи `question`/`answer` - сходится;
  `advice g502x --topic battery` -> 5 - сходится;
  `advice "изменить dpi"` -> 1 (g502x, DPI, hits
  [изменить, dpi]) - сходится; `advice "колесо"` -> 2 (g502x,
  g710) - сходится; `advice --topic battery` -> 6 устройств -
  сходится; `advice g710 --topic pairing` -> count 1 -
  сходится; `advice mифтэкаст` -> rc 1 - сходится; `help g710`
  -> алиас работает - сходится.
- `0.1.0-arm64-check.md`: `rustup target list --installed
  --toolchain stable-x86_64-pc-windows-msvc` содержит
  `aarch64-pc-windows-msvc` (установлен 29.12), gnu-тулчейн -
  `x86_64-pc-windows-gnu` + `x86_64-unknown-linux-gnu`:
  сходится с §2 отчёта. Границы честные: `ring`
  (`cc-rs` без ARM64-компилятора) и `v4l2-sys-mit` (без
  libclang) названы средовым лимитом, а не дефектом репозитория.
- `0.1.0-linux-build.md`: те же C-блокеры названы явно
  (`x86_64-linux-gnu-gcc`, `libclang`), «Проверяемым остался
  только нативный C-слой» - согласуется с §4.
- `0.1.0-optionsplus-synthetic.md`: отклонение от ТЗ
  (settings.db -> `cfg.json`) описано и обосновано
  (`options_plus.rs` не открывает SQLite); фикстура
  `tests/fixtures/optionsplus/cfg.json` + `profiles/prof-work.json`
  действительно в схеме адаптера; `plan_is_read_only_no_settings_db_created`
  снимает SHA-256 до/после - настоящая проверка read-only.
- `0.1.0-ui-light-keypad.md`: ключи `inspector.*` - в 24/24
  каталогах (`grep -c` по всем `locales/*.toml` = 8 на файл),
  `cargo test -p gearport-ui locale` -> `locale_files_have_the_
  same_keys ... ok`.
- `category::detect` (`gearport-device-registry/src/category.rs`):
  чистая таблица, без I/O; `Detected::control()` - константный
  вердикт (`Light` -> `Illumination`, `Keypad` -> `DryRun`);
  `046d:c902` (неизвестный Litra-PID) -> `None` - «никогда не
  угадывает» подтверждено тестом `an_unknown_identity_is_never_
  claimed`. Добавление `gearport-device-registry` в
  `gearport-desktop/Cargo.toml` аргументировано (комментарий в
  Cargo.toml, `0.1.0-ui-light-keypad.md:13-19`), контракт
  «desktop не трогает устройство» не нарушен: `inspector.rs`
  читает таблицы идентичности из снапшота, без HID-вызовов.

## 4. Гейты хеда волны (перепроверено в этом ревью)

Все прогоны - `D:\work\gearport\cargo-msvc.cmd`, хед `8f9c3e54`:

- `test -p gearport-cli` - 441 passed / 0 failed (в `0.1.0-advice-
  cli.md:99` заявлено 441 - сходится).
- `test -p gearport-advice` - 19 passed / 0 failed (заявлено 19).
- `test -p gearport-migrate` - 125 + 5 (интеграционные
  `options_plus_fixture`) / 0 failed (заявлено 125+5).
- `test -p gearport-device-registry` - 38 passed / 0 failed.
- `test -p gearport-desktop --bin gearport-desktop inspector` -
  27 passed / 0 failed, 997 filtered out (заявлено
  `0.1.0-ui-light-keypad.md:58-59`: 27 / 997 - сходится).
- `test -p gearport-ui locale` - `locale_files_have_the_same_keys`
  ok.
- `fmt --all -- --check` - rc 0.
- `clippy -p gearport-cli -p gearport-advice -p gearport-migrate
  -p gearport-device-registry --all-targets -- -D warnings` -
  rc 0, 0 предупреждений.
- `clippy -p gearport-desktop --all-targets -- -D warnings` -
  rc 0.

Паник в продуктовом коде новой волны не найдено: все `expect`/
`panic!` в `advice.rs`/`inspector.rs` - в `mod tests`; `grep
unwrap()` в новых файловых путях - пусто.

## 5. Что не являлось находкой

- `Cargo.toml` `gearport-desktop` (+`gearport-device-registry`):
  аргументирован (см. §3), чистый крейт, `Cargo.lock` +1 строка
  - согласуется.
- Поведенческая смена `advice`: старая `search()` (точное
  совпадение по устройству + подстрока фразы) заменена на
  `by_device` -> `by_words` -> `--topic`; для позиционных запросов
  вида `g502x`/`046d:c547` путь не изменился, для фраз - стал
  строже/мягче по словам. Это заявленный дизайн волны
  (`0.1.0-advice-cli.md:29-41`), не регрессия; JSON-схема явно
  повышена до 2, UI читает базу через `gearport_advice::search`
  напрямую (`features/advice.rs:111`), а не через JSON команды -
  «схема не сквозная» подтверждено.
- Английские строки в 23 локалях - задокументированное
  временное заполнение ( см. L-3).

## 6. Приоритет правок (для следующей волны)

1. H-2: синхронизировать `docs/USAGE.md:41-46` и
   `docs/CONFIGURATION.md:864-867` с контрактом `schema_version: 2`
   (флаг `--topic`, `question`/`answer`, верхний уровень).
2. H-1: переписать `README-GEARPORT.md` §«0.1.0 - состояние команд»
   под хед волны (убрать «код не менялся» и «`--topic` нет»).
3. H-3 + M-2: закрыть `CHANGELOG.md` - запись о волне 44
   (схема 2, `--topic`, инспектор, `device-registry`) и правку
   утверждения тега на `2e521ac5`.
4. M-1: `matched_devices` строить из фактических пунктов выдачи.
5. L-1..L-3: текст ошибки пустого запроса, опечатка в док-тексте,
   `ru.toml` `category_keypad`.

## 7. Откат

`git revert` коммита `wave45: review-wave44` - добавлен только
этот отчёт, код и конфиги не тронуты.