# Ревью волны 42 (смержено в 97009a35, ветка `wave43/w4`)

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w4`,
ветка `wave43/w4`. Зона ревью: `git diff 14b500ac..821c60fa` - 14
файлов; код только в трёх файлах (`openlogi-cli/src/cmd/light.rs`
+294/-26, `gearport-legacy/src/legacy/g600.rs` +52, `.../mod.rs` +57 -
все изменения legacy - тесты), остальное - отчёты, CHANGELOG,
README-GEARPORT, USAGE. Состав волны: 87907498 (72h-status-report),
946df597 (verification-0.3-final), 095e0723 (light-detect-verify),
1ee4224a (changelog-0.3alpha), fbfa6df6 (release-0.3-alpha-2),
c79001f3 (legacy-final-0.3), 9b145844 (review-wave41), 1b0985db
(litra-write-research), 821c60fa (фикс expect_err). Сборка и тесты
только через `D:\work\gearport\cargo-msvc.cmd` (rustc/cargo 1.101.0,
`stable-x86_64-pc-windows-msvc`). Код не менялся.

## Итог

**Critical: не найдено.** Паник, порчи данных, молча неверных
вердиктов нет: новый `plan`/`--confirm`-путь в `light.rs` чисто
возвращает ошибки, гейт по умолчанию не пишет, тесты зелёные.

**High: не найдено.** H-1 волны 41 закрыт внутри самой волны 42
(`1b0985db` перевёл три `assert!(..is_err())` на `unwrap_err()`,
`821c60fa` - на `expect_err`); на финальном хеде
`clippy -p openlogi-cli -p gearport-advice -p gearport-legacy
--all-targets -- -D warnings` - exit 0 (перепроверено ниже).
Релизные артефакты сверены побайтово и совпадают с отчётами.

**Medium: 4** - M-1: ложная строка и устаревший вердикт в
итоговой матрице верификации; M-2: реестр тегов и хеши в
72h-progress противоречат дереву; M-3: ложный пример `--vid 461` и
неполный состав CHANGELOG под тег 0.3-alpha; M-4: help-текст
`--confirm` читается наоборот.

**Low: 3** - L-1: владелец кодировщика и обещанный «вердикт» в
`0.3-litra-write.md`; L-2: `0.3-light-detect-verify.md`
прислоняется к опровергнутому утверждению; L-3: неиспользуемая
зависимость `openlogi-desktop` (не фатально, не воспроизводимо
дешёво).

## M-1. `0.3-verification-final.md`: чужие 1020 в строке `openlogi-cli main`, десктоп - 0 (MEDIUM)

Отчёт `946df597` (14:21, база `14b500ac`) - «итоговая верификация»
волны. Две проблемы в его сводной таблице:

1. Строка «`openlogi-cli (unittests, main / бинарь `gearport`) | 1020
   passed, 0 failed`» - ложна. Прямой прогон на хеде волны
   (`cargo-msvc.cmd test -p openlogi-cli`): `Running unittests
   src\main.rs ... test result: ok. 0 passed` - у `openlogi-cli` нет
   ни `tests/`, ни тестов в `main.rs` (каталог крейта содержит
   только `Cargo.toml`, `CHANGELOG.md`, `src`). Цифра 1020
   в этой волне закреплена за `openlogi-desktop`: `acceptance-0.3.md`
   («`openlogi-desktop` (bin) | 1020 passed»), `0.3-verification.md`
   («`openlogi-desktop (bin)` | ok, 1020»), `wave40-review.md`
   (`test -p openlogi-desktop`: 1020), `0.3-ui-light-keypad.md`
   («1018 до волны + новые тесты» = 1020). Сам отчет
   `946df597` тут же противоречит себе: строка «`openlogi-desktop
   (unittests, lib)` | 0 тестов». Итоговый аргумент «1608 passed»
   сложен из строк таблицы, то есть завышен ровно на чужую 1020
   (реальная сумма без неё - 588; на текущем хеде - 593: 433 + 123 +
   17 + 14 интеграционных).
2. Вердикт «полный гейт `clippy -- -D warnings` для `openlogi-cli`
   непроходим» верен только для его собственной базы `14b500ac` -
   и устарел на хеде волны: три `assertions_on_result_states`
   исправлены в этой же волне (`1b0985db` 14:33, `821c60fa` 14:34),
   на `821c60fa` клippy зелёный (перепроверено). Честно оговорено
   «HEAD `14b500ac`», но подан документ как итоговая матрица
   волны: читатель, принимающий его за состояние волны, получает
   красный гейт, которого на хеде уже нет.

Попутно подтверждено само тело отчёта: `test -p openlogi-cli` -
433/0 (lib; на базе `14b500ac` - 431, +2 теста из `1b0985db`),
`gearport-legacy` - 123/0 (lib) + 5 + 6 + 6 + 3 (интеграционные),
2 ignored (g710); `gearport-advice` - 17/0. Все зелёные.

Правка - документная: исправить строки таблицы (desktop = 1020,
`openlogi-cli` main = 0), пересчитать итог, указать, что на хеде
волны клippy зелёный.

## M-2. `72h-progress.md`: тег `0.3-alpha` и хеши, противоречащие дереву (MEDIUM)

Отчёт `87907498` (14:22) - финальный статус-свод. Три расхождения с
текущим деревом (все проверки - `git` на этом хеде):

1. §1.3 «Волна 41 (хед `14b500ac` = тег `0.3-alpha`)» и §2.3
   «`0.3-alpha` указывает на хед `14b500ac`» - ложь на хеде волны.
   Фактически: `git cat-file -p 0.3-alpha` - `object
   821c60fab8...` (тэггер `Anton`, unix-время 1798544132 = 14:35:32
   +0300), то есть тег указывает на финальный хед волны 42
   (`821c60fa`, 14:34:24), созданный через 13 минут после написания
   отчёта. Таблица «три аннотированных тега, все созданы 29.12»
   неточно и по составу: в реестре есть и `0.1` (`f550f527`,
   28.12, тэггер `Anton`), и ~80 апстримных `v*`-тегов
   (`aprilnea[bot]`). Строки `0.2` (`fa1ee02d`, 11:07:35) и `0.2.1`
   (`7482ef8f`, 12:47:41) - подтверждены, тэггер-время 11:11 и
   12:47 совпадает с таблицей.
2. §2.1, колонка `14b500ac`: «`clippy --all-targets -D warnings` -
   8/8 крейтов волн 41 (`0.3-gates-final.md`)» - ложное
   приписывание. `wave41-review.md` (H-1) прямо измерил на
   `14b500ac`: `clippy -p openlogi-cli --all-targets -- -D
   warnings` - exit 101 (3 ошибки), `--workspace` - то же.
   `0.3-gates-final.md` (`3587c8c0`, ветка w5/w6) не фиксирует
   свой хеш и был запущен до `14b500ac` (его база - волны до H-1);
   зелёный прогон 8/8 к `14b500ac` отношения не имеет.
3. §1.3 и §2.3 цитируют релизный зип «35 251 312 байт,
   `0EDDF789...DACAB5B6» - устаревшие цифры, которые та же волна
   уже заменила: `fbfa6df6` переписал `0.3-release-verify.md` /
   `0.3-release.md` на 35 254 656 / `1D9BC0D3...3DA091`, и это
   текущее состояние `w1\dist\` (пересчитано ниже, §«Чем
   проверено» п. 5).

Отдельно - граница релиза едино только на словах: артефакт собран
из `14b500ac` (MANIFEST: `commit: 14b500ac (wave42/w1)`,
`generated: 2026-12-29 14:20:22`), а тег `0.3-alpha` теперь на
`821c60fa`, i.e. зип и тег - разные деревья: в архиве нет ни
`light plan`, ни `--confirm`-гейта (они въехали в `1b0985db` после
сборки). Отчёт сам честно фиксирует хед артефакта, но как
итоговая сводка волны он оставляет readers без явного предупреждения
об этом расхождении.

Правка - документная: обновить таблицу тегов (0.3-alpha ->
821c60fa, 14:35:32), строку клippy (красный на 14b500ac по
замеру wave41-review; зелёный на хеде волны), цифры зипа; добавить
оговорку «артефакт != тег».

## M-3. `CHANGELOG.md`/`README-GEARPORT.md`: ложный пример `--vid 461` и неполный состав под тегом (MEDIUM)

1. `1ee4224a` в секции `[0.3.0-alpha] > Fixed` утверждает:
   «`light detect` принимает `0x`-префикс и десятичные USB-ids
   (`--vid 0x046d` / `--vid 461`)». Пример ложен: `461` (dec) =
   `0x01CD`, а `0x046d` = `1133` (dec). Живой прогон на хеде
   (`target/debug/gearport.exe`, `821c60fa`):
   `gearport light detect --vid 461 --pid 1` ->
   `01cd:0001 - не опознано ни одной семьёй` (RC 0);
   `gearport light detect --vid 1133 --pid 51456` ->
   `046d:c900 - Litra Glow (light) [illumination]` (RC 0). Правильный
   пример - `--vid 1133` (его же даёт `0.3-light-detect-verify.md`
   строка 4). Ложь в публичном CHANGELOG - тот самый класс
   «ложного утверждения», что M-1 волны 41.
2. Секция `[0.3.0-alpha]` (и «0.3-alpha - что нового» в
   `README-GEARPORT.md`, оба из `1ee4224a`, 14:22) не упоминает
   ни `light plan`/`describe`, ни `--confirm`-гейт - возможности,
   въехавшие в эту же волну (`1b0985db`, 14:33). Тег `0.3-alpha`
   указывает на `821c60fa`, то есть на дерево, где гейт и план уже
   есть, а release-нотки тега их не описывают: для `on`/`off`/
   `brightness`/`temperature` по умолчанию теперь dry-run, и это
   не отражено ни в CHANGELOG, ни в README (в `docs/USAGE.md`
   - отражено, `1b0985db`).

Правка - документная: `--vid 1133` вместо `--vid 461`; в
`[0.3.0-alpha]` добавить `light plan` и `--confirm`.

## M-4. Help-текст `--confirm` читается наоборот (MEDIUM)

`crates/openlogi-cli/src/cmd/light.rs:83-86` (`ConfirmDeviceArgs`):
документ-комментарий к полю `confirm` - «Perform the write. Without
it the command prints the dry-run plan and touches the light.» -
потеряно отрицание. Живой вывод: `gearport light on --help` ->
«`--confirm`  Perform the write. Without it the command prints the
dry-run plan and touches the light». То есть справка гейта безопасности
утверняет обратное поведению: без `--confirm` ничего не пишется
(код верен: `set_power`/`set_brightness`/`set_temperature` при
отсутствии флага возвращают `print_plan`, байты не уходят).
Пользователь, читающий справку, получает неверную модель
безопасности - в сторону ложной тревоги, не в сторону записи.
Правка - одно слово в doc-комментарии («...and touches nothing»),
с следующий его сборкой; в этой волне не менялось (зона - код).

## L-1. `0.3-litra-write.md` / `light.rs`: чужой владелец кодировщика и обещанный «вердикт» (LOW)

- `0.3-litra-write.md` §2: «байты берутся из `openlogi-hidpp`'s
  `encode_command`» - неверный владелец. Кодировщик -
  `openlogi-device/src/write/litra.rs::encode_command` (ре-экспорт
  `openlogi-device/src/write.rs:91` как `encode_litra_command`;
  `openlogi-hid` ре-экспортит `openlogi_device::write`), а
  `openlogi-hidpp` - форк протокола, своего `encode_command` не
  имеет. Сам код в `light.rs:405` зовёт верный символ
  (`openlogi_hid::write::encode_litra_command`), а doc-комментарий
  `print_plan` (строки 383-385) ссылается на носуществующий
  `[openlogi_hid::write::encode_command]` - битая ссылка.
- §2 обещает, что `plan` печатает «имя модели и вердикт
  (`illumination`)»: в `plan_text` (модель, control, канал, raw
  отчёт, диапазоны) строки вердикта/категории нет.

## L-2. `0.3-light-detect-verify.md` §4 прислоняется к опровергнутому (LOW)

Отчёт (`095e0723`) в §4 как подтверждение пишет: «Подкоманд
`list` и `search` в CLI нет - это уже зафиксировано в
`0.3-verification.md` («отдельной подкоманды `advice` в CLI
нет»)». Это утверждение `0.3-verification.md` - ровно тот M-1
из `wave41-review.md`, признанный ложным («`advice` - основная
команда, `help` - видимый алиас»). Вывод самого отчёта верен и
независим: `AdviceArgs` (`crates/openlogi-cli/src/cmd/advice.rs:19-24`)
- одна позиционная `QUERY`, подкоманд `list`/`search` у `advice`
нет; живой прогон это подтверждает (`advice list` - поиск
подстроки, RC 0; `advice search battery --json` - RC 2). Но
ссылка на опровергнутое доказательство в отчёте, написанном через
полчаса после ревью, - повтор тот же класс ошибки.

## L-3. Неиспользуемая зависимость `openlogi-desktop` (LOW, повтор)

`946df597` фиксирует «`warning: unused dependency openlogi-device`
(манифест `openlogi-desktop`)». Зависимость действительно
неиспользуема (`grep openlogi_device` - пусто в `src/` и
`build.rs`; `openlogi-desktop/Cargo.toml:93`). Воспроизвести
предупреждение без полного gpui-сборки не удалось (дорого);
отчёт сам классифицирует его как не-фатальный, тест-гейт
зелёный. Оставлено как есть.

## Что проверено и чем

Все прогоны - `D:\work\gearport\cargo-msvc.cmd`, хед `821c60fa`.

1. **Состав волны**: `git diff 14b500ac..HEAD --stat` - 14 файлов;
   код: `openlogi-cli/src/cmd/light.rs` (+294/-26), `gearport-legacy`
   (`g600.rs` +52, `mod.rs` +57 - только тесты), `docs/USAGE.md`,
   `CHANGELOG.md`, `README-GEARPORT.md`, 9 отчётов. `git show
   14b500ac` - правка только `light.rs` (+27/-2).
2. **Тесты**: `test -p openlogi-cli` - 433/0 (lib), 0 (main), 0
   (doc); `test -p gearport-legacy` - 123/0 (lib), 5/0
   (`decode_corrupt`), 6/0 (`fixture_evidence`), 6/0
   (`fixture_parsers`), 3/0 (`replay`), 1+1 ignored (`g710_*`);
   `test -p gearport-advice` - 17/0; `test -p gearport-qa` - 35/0
   (lib) + 3/0 + 3/0 + 3/0 + 4/0 + 5/0 + 5/0. Все RC 0, все
   «ok». Новые тесты волны - на месте и зелёные
   (`payload_contents_never_change_the_interpretation`,
   `parse_frame_g600_errors_propagate_through_the_gate`,
   `from_id_refuses_every_form_but_the_exact_lowercase`,
   `light_plan_parses_each_control`,
   `plan_text_shows_the_exact_report_a_confirmed_write_would_send`,
   `usb_ids_accept_hex_prefix_and_decimal` с `expect_err`).
3. **Клippy/form**: `clippy -p openlogi-cli -p gearport-advice -p
   gearport-legacy --all-targets -- -D warnings` - exit 0 (H-1
   закрыт); `fmt -p openlogi-cli -- --check` - RC 0.
4. **Живой прогон** (`target/debug/gearport.exe`, только чтение):
   `light --help` - `plan ... [aliases: describe]` виден;
   `light detect --vid 046d --pid c900` -> `046d:c900 - Litra Glow
   (light) [illumination]` RC 0; `--vid 1133 --pid 51456` - то же;
   `--vid 461 --pid 1` -> `01cd:0001 - не опознано` (M-3);
   `light plan on --device ghost` -> ошибка, RC 1 (фейковый
   селектор не проходит); `light on` (без `--confirm`, без
   железа) -> «no supported standalone light found», RC 1;
   `light on --confirm` - RC 1 (нет железа; ничего не записано);
   `advice battery --json` -> `schema_version: 1`, `count: 122`,
   `private_suppressed: true`.
5. **Релизные артефакты** (`w1\dist\`, перезаписаны `fbfa6df6`):
   зип 35 254 656 байт, SHA-256 `1D9BC0D3...3DA091` - пересчитан,
   совпадает с сайдкаром; внутри `SHA256SUMS.txt` - 6/6 записей
   сходятся (независимый пересчёт по членам архива);
   `openlogi-installation.json` - 38 байт, `A192A5B3...9EB67F`;
   `MANIFEST.txt` - 803 байта, `D5D44555...6D484B1F`... хеши
   `openlogi-agent.exe` (`129AD2F1...`), `openlogi-desktop.exe`
   (`90AEB15C...`), `openlogi-overlay.exe` (`4DAD577D...`)
   побайтово равны хешам прогона на `b9da9769` (утверждение
   «не перекомпилировались, кэш» - правда); `gearport.exe`
   (14 273 024, `748376E4...FBADA60C`) - новый, H-1 + wave41-код.
   `w7\dist\` (MANIFEST `commit: b9da9769 (wave41/w7)`,
   `generated: 14:12:28`, без зипа и overlay) - как описано в
   72h-progress §2.3; размеры (`14 263 296` / `25 084 928` /
   `44 590 592`) совпадают.
6. **Теги**: `0.2` -> `fa1ee02d` (тэггер 11:11:02), `0.2.1` ->
   `7482ef8f` (12:47:46), `0.3-alpha` -> `821c60fa` (14:35:32),
   `0.1` -> `f550f527` (28.12); апстримные `v*` - `aprilnea[bot]`.
   Коротких тегов нет на `origin` (`git ls-remote --tags origin
   "refs/tags/0.*"` - пусто), волновые ветки локальны.
7. **Данные и реестр**: 6 файлов `gearport-advice/data/*.json` -
   20/21/20/21/20/20 пунктов (независимый подсчёт);
   `category::detect(0x046d, 0xc354)` -> `Keypad`/`DryRun`
   (`openlogi-device-registry/src/category.rs`); G600:
   `0xf0` - любая длина, `0xf3`-`0xf5` - ровно 154 байта,
   `G600_PROFILE_LEN = 154`; канал записи - `0x1990` + raw-фолбэк
   (`write/litra.rs`, `DECISIONS.md` 2026-10) - заявление
   `channel_label()` в `light.rs` соответствует драйверу.
8. **Инкрементальность сборки** (утверждение `fbfa6df6`):
   `git diff --stat b9da9769..14b500ac` - код только в
   `openlogi-cli` (`cmd.rs`, `advice.rs`, `light.rs`, `lib.rs`),
   остальное - документы/скрипты; «перекомпилирован только
   `openlogi-cli`, остальные из кэша» - не противоречит.

## Вывод

Волна 42 функционально чистая: `light plan`/`--confirm` - рабочий
dry-run-гейт без паник и без дрейфа от кодировщика драйвера;
тесты волны и все смежные наборы зелёные; H-1 волны 41 закрыт
внутри же волны; релизные артефакты (`w1\dist\`) сходятся
побайтово. Все находки - о честности и свежести итоговых
документов: M-1 (матрица верификации: чужие 1020 и клippy,
которого уже нет), M-2 (теги и зип в 72h-progress), M-3 (пример
`461` и неполный CHANGELOG под тегом), M-4 (help-текст гейта -
единственная правка, требующая касания кода: одно слово в
doc-комментарии). Правки - документные, кроме M-4; код-гейты
зелёные, перезапускать волну целиком не требуется.

Перенос с волны 41 (вне зоны этой задачи, зафиксировано для
полноты): утверждения `0.3-verification.md` (M-1 wave41) остались
неисправлены и снова процитированы волной 42 (L-2); `0.3-pr-draft.md`
(M-2 wave41, битый текст) не тронут; L-1..L-4 волны 41
(`--redact-serial`, счётчик бинарников, `gearport help` в
документации) - без движения.

Откат: `git rm docs/reports/wave42-review.md` + коммит; код
не менялся.