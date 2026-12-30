# Ревью волны 41 (смержено в 3ea8bdce, ветка `wave41/w3`)

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w3`,
ветка `wave42/w3`. Хед волны: `14b500ac` (fix(cli): light detect accepts
0x prefix and decimal USB ids); база волны: `b9da9769` (merge wave40:
wave40/w8). Зона ревью: `git diff b9da9769..HEAD` - 17 файлов, из них
код только `gearport-cli` (`cmd.rs`, `cmd/advice.rs`, `cmd/light.rs`,
`lib.rs`); остальное - отчёты, документация, скрипт упаковки.
Сборка и тесты только через `D:\work\gearport\cargo-msvc.cmd`
(cargo 1.101.0, `stable-x86_64-pc-windows-msvc`). Код не менялся.

## Итог

**Critical: не найдено.** Паники, утечки, порча данных, молча неверные
вердикты - нет: `advice`-команда и `parse_hex_u16` чисто возвращают
ошибки, вывод читается, живой прогон правильный.

**High: 1** - сам коммит фикса H-1 (`14b500ac`) сломал гейт
`clippy --all-targets -D warnings`: три `clippy::assertions_on_result_states`
в тестах `light.rs` (H-1).

**Medium/Low** - ложные утверждения в `0.1.0-verification.md` (M-1),
битый текст в `0.1.0-pr-draft.md` (M-2), прочее - L-1..L-4.

## H-1. Фикс H-1 волны 40 сам сломал клippy-гейт (HIGH)

`14b500ac` («fix(cli): light detect accepts 0x prefix and decimal USB
ids (wave40 review H-1)») добавил в `crates/gearport-cli/src/cmd/light.rs`
тест `usb_ids_accept_hex_prefix_and_decimal` с тремя
`assert!(super::parse_hex_u16(..).is_err())` (строки 601-603).
Воркспейс-линты запрещают `assert!` на `Result`-состояниях
(`clippy::assertions_on_result_states`, включён `style`-группой и
 `-D warnings` в CI). Факт (проверено на этом хеде):

```
> cargo-msvc.cmd clippy -p gearport-cli --all-targets -- -D warnings
error: called `assert!` with `Result::is_err`
   --> crates\gearport-cli\src\cmd\light.rs:601:9
   [... 602:9, 603:9 - те же три ...]
error: could not compile `gearport-cli` (lib test) due to 3 previous errors

> cargo-msvc.cmd clippy --workspace --all-targets -- -D warnings
EXIT 101 (те же 3 ошибки; `clippy -p gearport-cli` без --all-targets
- чисто, т.е. ломается только test-таргет)
```

Влияние: `ci.yml` (`clippy` job, строка 191: `cargo clippy --workspace
--all-targets -- -D warnings`) и `windows-x64.yml` (то же зеркало) на
хеде волны красные; правило «сдавать только зелёный» нарушено коммитом,
которым волна закрывала найденное в волне 40 ревью H-1. Сами три
asserта - единственный дефект: разорвать `assert!(..is_err())` на
`..unwrap_err()` (или `assert!(matches!(.., Err(_)))`) - локальный
фикс одной строки на каждый. Открытых тестов `light.rs` это не
ломает: `cargo test -p gearport-cli` - 431 passed, 0 failed.

Рекомендация: отдельным коммитом перевести три assert'а на
`unwrap_err()` и перезапустить `clippy -p gearport-cli --all-targets
-- -D warnings` (и `fmt --check` - он чист).

## M-1. `0.1.0-verification.md`: ложные утверждения о поверхности CLI (MEDIUM)

`docs/reports/0.1.0-verification.md` (коммит `259ba93f`, `wave41/w7`)
в «Примечаниях» утверждает:

- «`light list` - команды `light detect` нет; `list` и есть discovery»
  (строка 39);
- «`advice list` - отдельной подкоманды `advice` в CLI нет» (строка 33).

Оба утверждения ложны и на хеде волны, и на собственном дереве автор
отчёта:

- `light detect` существует уже с волны 40 (`7ffbad3d`): в дереве
  `259ba93f` `LightCmd::Detect` на месте (`cmd.rs:74` - `Help`,
  `light.rs:20` - `Detect(DetectArgs)`), а живой прогон волны 40
  (wave40-review §4) подтвердил `light detect --vid 046d --pid c900`
  -> `046d:c900 - Litra Glow (light) [illumination]`;
- подкоманда `advice` вьехала в волну 41 (`0a39e40b`, смержен в
  `7cf6b5f7`, т.е. ДО мержа w7 - `07b433a5` унаследовал `Advice`).
  На хеде волны `gearport advice` - основная команда, `help` -
  видимый алиас (`gearport --help`: «advice ... [aliases: help]»).
  Тот же текст «команды нет» уже был отмечен в wave40-review как M-1
  (про `0.1.0-demo.md`) - волна 41 воспроизвела ту же ошибку в своём
  итоговом отчёте.

Формально отчёт написан на ветке w7 без advice-изменений, но подан
как «Итоговая матрица» волны; читатель, принимающий его за состояние
волны, получает неверную карту CLI. Исправление - правка примечаний
(отдельный отчёт/коммит), не кода.

## M-2. `0.1.0-pr-draft.md`: битый текст (MEDIUM)

`docs/reports/0.1.0-pr-draft.md` (коммит `5d76aae2`) содержит явные
артефакты автодополнения/обрывки, которые нельзя отдавать ни
ревьюеру, ни апстриму:

- строка 10: «Настоящий документ - нарезка на Adapter PR» -
  бессвязный обрывок (латиница вместо ожидаемых слов;
  смысл - «нарезка на PR-ы» потерян);
- строка 40: «`CLIsrc/lib.rs`» - потерянный префикс `gearport-`
  (в разделе A файла нет: `gearport-cli/src/lib.rs`);
- строка 42: «... для апстрима это внутренний артефакт, đề
  ArgumentOutOfRangeException обсудить включение» - в посередине
  фразы вставлен идентификатор исключения (видимо, автодополнение
  редактора), фраза бессмысленна.

Документ - черновик для апстрима; такие обрывки дискредитируют
весь текст. Правка - вычитать и переписать три места.

## L-1..L-4 (низкая серьёзность)

- **L-1.** `advice --redact-serial` - мёртвый флаг с пустым
  обещанием: хелп-текст «Replace private values with `<redacted>`
  instead of hiding them» не реализуем - в базе `gearport-advice`
  приватных значений нет (сам `0.1.0-advice-cli.md` §1.1 это честно
  говорит), флаг лишь конфликтует с `--include-private` и ни на что
  не влияет (единственный выход - поле `private_suppressed`, которое
  зависит только от `--include-private`). Либо убрать `--redact-serial`
  из `advice`, либо переформулировать хелп («нет приватных значений
  для маскировки»).
- **L-2.** Расхождение счётчика бинарников между отчётами:
  `acceptance-0.1.0.md` §2 - «67 бинарников», `0.1.0-verification.md`
  «68 бинарников (48 + 20 doctest)». Прямых противоречий в
  прогонах не видно (разные типы таргетов в учёте), но цифры
  стоит свести.
- **L-3.** Пользовательская документация не отражает переименование:
  `docs/USAGE.md` (строка 36) и `README-GEARPORT.md` § «`gearport
  help` (0.1.0)» (строка 420) всё ещё подают `gearport help QUERY`
  как основную команду; `advice` не упомянут как имя. Это не ложь
  (алиас работает, живой прогон: `help g502x` -> RC=0), но
  основная команда пути в docs отсутствует.
- **L-4.** Артефакты `0.1.0-release.md`/`0.1.0-release-verify.md` уже
  не воспроизводимы: `D:\work\gearport-wt\w1\dist\` перезаписан
  более поздней сборкой (MANIFEST: `commit: 14b500ac (wave42/w1)`,
  `generated: 2026-12-29 14:20:22`). Таблица хешей волны 41
  (`52A0282C...` для `gearport.exe`, сайдкар `2CAF85C7...`) с
  текущим диском совпадает лишь частично - три хеша
  (agent/desktop/overlay) совпали, `gearport.exe`, `MANIFEST.txt`,
  зип и сайдкар - новые. Это не ошибка отчёта (он честен про свой
  прогон), но повторная верификация по текущему `dist\` теперь
  невозможна; если хеши 0.1.0 ещё нужны - пересобрать по
  `b9da9769`, а не по хеду.

## Что проверено и чем

1. **Состав волны**: `git diff b9da9769..HEAD --stat` - 17 файлов;
   код только в `gearport-cli` (4 файла, +301/-91), остальное -
   `docs/reports/*` (9 отчётов), `README-GEARPORT.md`,
   `docs/USAGE.md`, `docs/CONFIGURATION.md`,
   `scripts/package-release-0.1.0.cmd`; вне зоны - только
   удаление `scratch_widgets.txt` (`5dbd7062`).

2. **Тесты (все через `cargo-msvc.cmd`)**:
   - `test -p gearport-cli`: **431 passed, 0 failed** (430 -
     отчётность `0.1.0-advice-cli.md` + 1 тест `usb_ids_accept_...`
     из `14b500ac`; старая база - 423);
   - `test -p gearport-advice`: **17 passed, 0 failed**;
   - `clippy -p gearport-cli` (без `--all-targets`): чисто;
     `clippy -p gearport-cli --all-targets -- -D warnings`: **101**
     (3 ошибки, H-1);
     `clippy --workspace --all-targets -- -D warnings`: **101**
     (то же);
   - `fmt -p gearport-cli -p gearport-advice -- --check`: без
     диффов; `fmt --all -- --check`: EXIT 0.

3. **Живой прогон CLI** (`target/debug/gearport.exe`, только
   чтение, хед `14b500ac`):
   - `advice --help` - все шесть устройств базы перечислены;
   - `advice c310 --json` - `schema_version: 1`, `count: 21`,
     `private_suppressed: true`, 21 пункт (сходится с
     `0.1.0-advice-cli.md`);
   - `advice 046d:c547 --json` - `device: c547`, `count: 20`;
   - `advice common --json` - `count: 20`, `private_suppressed: true`;
   - `help g502x` - алиас работает, RC=0 (текст с `[DPI]`);
   - `advice zzz-нет-такого` - RC=1, подсказка с именами устройств;
   - `advice g502x --include-private --redact-serial` - RC=2
     (клап-конфликт);
   - `advice` (без запроса) - RC=2 (`<QUERY>` обязателен);
   - `light detect --vid 0x046d --pid 0xc900` -
     `046d:c900 - Litra Glow (light) [illumination]`, RC=0 (H-1
     закрыт по существу);
   - `light detect --vid 1133 --pid 51456` - та же строка
     (0x046d:0xc900), т.е. десятичный разбор работает;
   - `light detect --vid 046d --pid c901` - `046d:c901 - Litra Beam
     (light) [illumination]`;
   - `light detect --vid 046d --pid c354` - `046d:c354 - MX Creative
     Keypad (keypad) [dry-run]`;
   - `light detect --vid 046d --pid 9999` - «вердикта нет», RC=0
     (честный отказ, без угадывания);
   - `light detect --vid c900` (без `--pid`) - RC=2 (`requires pid`);
   - `light list` - `No supported standalone lights found.`, RC=0;
   - `devices` - RC=0, 4 устройства (receiver 046d/c547, G502 X LS
     409f, C310 081b/uvc, G710 c24d/raw) - совпадает с
     `0.1.0-verification.md` строка 6.

4. **Данные базы советов**: независимый подсчёт по
   `crates/gearport-advice/data/*.json` - common 20, g502x 21, g710
   20, c547 20, c310 21, mic-c310 20 - ровно как в
   `0.1.0-advice-20.md`/`0.1.0-release.md`.

5. **Инварианты, на которые ссылаются отчёты**:
   `PROTOCOL_VERSION = 49` (ipc.rs:209) - подтверждено;
   `LITRA_BEAM_PRODUCT_ID = 0xc901` (litra.rs:10) - подтверждено;
   `keypad_vendor.rs` существует (`gearport-device/src/lib.rs:21`);
   `packaging/winget/EightPaws.Gearport.yaml` - плейсхолдеры
   (64 нуля, `PackageVersion: 0.1.0`, URL v0.1.0) - как заявлено в
   `acceptance-0.1.0.md` §3.1.

6. **`0.1.0-verification.md`** - матрица прочитана целиком; утвер
жения строк 8/11/12 (help g710, light list, diag legacy)
соответствуют хеду; примечания - ложь (M-1). Строка 3
(`test --workspace --no-fail-fast` - 5592/7) не перезапускалась
(полный гейт вне зоны времени ревью), но 7 падений (overlay-брендинг
4, xtask 3) совпадают с `0.1.0-workspace-tests.md` и волна 40 их
не трогала.

7. **`0.1.0-release-verify.md`** - порядок выполнения правдоподобен
   (скрипт прочитан: `[1/7]`..`[7/7]`, контроль 6 стейдж-файлов,
   пересчёт хешей, распаковка + сверка); хеши таблицы - см. L-4
   (артефакты на диске перезаписаны).

## Вывод

Волна 41 функционально чистая: `advice`-команда, алиас `help`,
`vid:pid`/подстрочный поиск, вердикты `category::detect`, данные
базы - всё соответствует отчётам, живой прогон правильный.
Единственная серьёзная находка - H-1: коммит, закрывавший ревью
волны 40, сам сломал клippy-гейт воркспейса (3 ошибки
`assertions_on_result_states` в тестах `light.rs`); CI-джобы
`clippy` и `clippy (windows)` на хеде волны красные. Нужен
отдельный коммит: три `unwrap_err()` вместо `assert!(..is_err())`,
перезапуск гейта. Отчёты волны - с ложными утверждениями
(M-1: «команды `advice`/`light detect` нет») и битым текстом
(M-2: `0.1.0-pr-draft.md`) - правки документные, код не трогать.