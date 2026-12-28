# Wave28 - ревю: ветка `wave29/w3`, режим read-only

Дата ревю: 28.12.2026 (RTZ 2, UTC+03). Worktree: `D:\work\gearport-wt\w3`,
ветка `wave29/w3`, HEAD `55c981aa` (merge wave28: wave28/w9).

Область ревю - 8 коммитов волны 28 (каждый с родителем `0d0f1132`):

| Коммит | Тема | Что тронуто |
|---|---|---|
| `1a08dfd8` | gates-fix-non-desktop | `openlogi-cli/src/cmd/g710.rs` (формат), отчёт |
| `69997df8` | g710-live-proof | отчёт |
| `7ed6fb70` | desktop-corpus-gates | `openlogi-desktop` (формат + 1 тест), отчёт |
| `f184f8e4` | ui-import-review | отчёт |
| `3ef88c5e` | review-wave27 | отчёт |
| `9eca6ffc` | ui-screenshot | `scripts/capture-ui.ps1`, PNG, отчёт |
| `c270b7b4` | release-verify-4 | `build-release.log`, `package-release.log`, отчёт |
| `57c725e2` | acceptance-final | `acceptance.md`, `0.1-release.md` |

Инструментарий: только `D:\work\gearport\cargo-msvc.cmd` (MSVC,
`stable-x86_64-pc-windows-msvc`). Код не менялся; правки только в этом
файле.

## Итог

- CRITICAL: не найдено.
- HIGH: 2 (см. ниже).
- MEDIUM: 4 (наблюдения, не блокирующие).

Изменения кода в волне минимальны и безопасны: `g710.rs` - чистый
реформат (проверено: `fmt -p openlogi-cli -- --check`, RC 0);
`corpus.rs` - единственное семантическое изменение волны (офлайн
`snapshot.standalone` в тесте), тест зелёный на объединённом дереве.
Находки - в отчётах волны: один ложный вердикт гейта и один
недоказуемый «живой» отчёт.

## HIGH-1: `7ed6fb70` (desktop-corpus-gates) - ложный вердикт про
`clippy -p openlogi-desktop`

`0.1-desktop-gates.md`, строка 38 (цитата):

> | Clippy | `cargo-msvc.cmd clippy -p openlogi-desktop --all-targets --
> -D warnings` | exit 0; единственные предупреждения - уже существующие
> манифест-варнинги (unused `description`, `openlogi-permissions`) |

Факт, прогон в этой ревю на текущем дереве (`55c981aa`):

```
cargo-msvc.cmd clippy -p openlogi-desktop --all-targets -- -D warnings
EXIT=101; 11 ошибок (различных):
  unnested_or_patterns            inspector.rs:122
  too_many_lines 106/100          views.rs:484
  needless_pass_by_value          import_wizard.rs:221
  trivially_copy_pass_by_ref      import_wizard.rs:824
  match_same_arms                 app.rs:404; import_wizard.rs:249
  redundant_closure               import_wizard.rs:446-447
  map_unwrap_or                   import_wizard.rs:984
```

База волны `0d0f1132` не могла дать RC 0 на этой команде: файл
`crates/openlogi-desktop/src/windows/import_wizard.rs` (носитель 9 из
11 ошибок) существовал на базе (1104 строки; введён флэш `3c9e0229`
волны 27, `git merge-base --is-ancestor 3c9e0229 0d0f1132` - да), а
`7ed6fb70` тронул его только реформатом (107+/92-): реформат не чинит
семантические линты. Карта приёмки той же волны (`acceptance.md` §3,
строка 59) фиксирует ровно те же 11 ошибок и RC 101. Отчёты `7ed6fb70`
и `57c725e2` внутри одной волны противоречат друг другу; прогон этой
ревю встаёт на сторону `57c725e2`.

Вывод: строка «clippy desktop exit 0» в `0.1-desktop-gates.md`
недостоверна. Сама правка `7ed6fb70` (тест
`contributed_corpus_projects_identity_battery_capabilities_and_detail_tabs`
+ реформат) при этом работает - см. §4.

Рекомендация: считать строку Clippy в `0.1-desktop-gates.md`
недостоверной; источник истины - `acceptance.md` §3 (RC 101, 11
ошибок). Красные `fmt`/`clippy`-desktop на дереве волны зафиксированы
и приняты как ЧАСТИЧНО - это честно; но опираться на вердикт
`7ed6fb70` при приёмке нельзя.

## HIGH-2: `69997df8` (g710-live-proof) - отчёт ссылается на
несуществующий коммит, значения шагов внутренне противоречивы

Шапка `hw-g710-live-proof.md`: «Worktree: `D:\work\gearport-wt\w3`,
ветка `wave28/w3` (HEAD `0d1811f7`)».

Факт: `0d1811f7` не является объектом репозитория -
`git cat-file -t 0d1811f7` даёт `fatal: Not a valid object name`;
`git rev-parse --disambiguate=0d1811` пуст; в `git log --all` и
reflog не встречается. Фактический кончик `wave28/w3` - `69997df8`
(родитель `0d0f1132`). Привязка «живого» прогона к дереву не
разрешается: заявленный коммит отсутствует.

Значения шагов отчёта также взаимно исключают:

- шаг 1: `status` -> `M1-M3/M-R LEDs: 0x02`; шаг 2: `backup` того же
  пре-состояния -> `feature 6 (LEDs): 0x20` (0x02 != 0x20);
- шаг 3: запись `leds 0x10 --yes`, readback `[10]`; шаг 4: `status` ->
  `0x01`, текст «ниббл сменился 0x02 (M2) на 0x01 (M1)» - запись
  `0x10` не порождает ниббл `0x01`;
- шаги 5-6: `leds 0x20 --yes` и финальный `backup` `0x20` названы
  «возвратом к значению бэкапа», хотя пре-состояние в `status` было
  `0x02`;
- итог отчёта: «смена ниббла 0x02 -> 0x01 -> 0x02 полностью обратима»
  - при том что в шагах записаны `0x10`/`0x20`, не являющиеся
  битами M1-M3/M-R (`0x01/0x02/0x04/0x08`).

Прогон живого железа в этой ревю не выполнялся (аппаратная зона вне
доступа), поэтому содержательная правда LED-переходов одновременно не
опровергнута и не подтверждена. Но как доказательство отчёт
непригоден: задекларированный коммит не разрешается, а числа шагов
противоречат друг другу.

Рекомендация: переписать `hw-g710-live-proof.md` с фактическим HEAD
(`69997df8`) и самосогласованным журналом (один источник значений:
либо `status`, либо `backup`, с явным указанием фичи и маски), либо
снять отчёт из доказательной базы приёмки.

## MEDIUM (не блокируют, зафиксировать)

1. **Карта приёмки оценивает базу, а не итоговое дерево.**
   `57c725e2` (acceptance-final) и `0.1-release.md` прямо оценивают
   `0d0f1132` («на `0d0f1132`»). На этом дереве `fmt --all --check`
   даёт 44 блока; на фактическом дереве волны `55c981aa` - 5 (остаток
   только `openlogi-agent`/`openlogi-agent-core`: `mock_agent.rs:76`,
   `server.rs:32`, `migrate.rs:217/230/258`); `openlogi-cli` и
   `openlogi-desktop` - чисты. Числа карты приёмки верны для базы,
   но не описывают дерево, которое собирается в релиз.
2. **Два взаимно исключающих состояния `dist\` в одной волне.**
   `c270b7b4` (release-verify-4, w8): `MANIFEST.txt` пересобран на
   `0d0f1132`, новые хэши `A38B.../0B7E...`; `57c725e2`
   (acceptance-final, w9): «Артефакты застейжены на `121565fa` и НЕ
   пересобраны». На диске: `w8/dist` = `0d0f1132`, `w9/dist` =
   `121565fa`. Один канонический артефакт волны не назван ни в одном
   отчёте.
3. **Хост-данные в трекаемых артефактах.** `build-release.log` и
   `package-release.log` (оба в индексе git) содержат абсолютные
   пути `D:\work\gearport-wt\w8\...`; `release-verify-4.md` и
   `0.1-release.md` в текстах проверок упоминают hostname/username
   (`megasuper`, `greensneak`). Сам `MANIFEST.txt` чист (проверено
   по содержимому `w8/dist` и `w9/dist`), но «чистота» распространяется
   только на манифест.
4. **Опечатки и артефакты в текстах.** `scripts/capture-ui.ps1:124` -
   комментарий `#_daем ...` (артефакт); `ui-screenshot.md` - «Logi
   C300» при фактической C310 (PNG и `acceptance.md` подтверждают
   C310); `ui-import-review.md` §7 - «тараск» (тарпк), «песочки»;
   `wave27-review.md` - фраза «это девяностый из ФАБРИК файлового
   контракта» (бессмыслица). На гейты не влияет, но снижает
   доверенность к отчётам.

## Проверено и зелёное (воспроизводимо, `D:\work\gearport\cargo-msvc.cmd`)

- `test -p openlogi-cli g710` - 15 passed (утверждение
  `hw-g710-live-proof.md` о гейтах CLI подтверждено).
- `test -p openlogi-desktop --bin openlogi-desktop
  contributed_corpus_projects_identity_battery_capabilities_and_detail_tabs`
  - 1 passed (правка `7ed6fb70` работает на текущем дереве).
- `test -p openlogi-desktop` - 962 passed, 0 failed (утверждение
  `0.1-desktop-gates.md` подтверждено).
- `test -p gearport-legacy` - 86 lib + 5 `decode_corrupt`, 2 живых
  теста `#[ignore]` не запускались (аппаратная зона).
- `test -p openlogi-ipc --test wire_format` - 38 passed.
- `fmt -p openlogi-cli -- --check` - RC 0 (правка `1a08dfd8`
  корректна); `fmt -p openlogi-desktop -- --check` - RC 0.
- `fmt --all -- --check` на `55c981aa` - 5 блоков, все в
  `openlogi-agent`/`openlogi-agent-core` (вне зон волн 28).
- `clippy -p openlogi-desktop` (и с `--all-targets`) `-- -D warnings`
  - RC 101, 11 ошибок: см. HIGH-1.
- `dist\MANIFEST.txt`: `w8` = `0d0f1132` (`A38B.../0B7E...`), `w9` =
  `121565fa` (`B1E201.../90EBFD...`); хост-данных в манифестах нет.
- PNG `docs/reports/ui-0.1-main.png` - 1280x820, тёмная тема,
  «Устройства», счётчик 2: G502 X LS (Слот 1), Lightspeed receiver
  `046dc547`, Logi C310 HD WebCam - соответствует описанию
  `ui-screenshot.md`, кроме C300/C310 (см. MEDIUM-4).
- Все 8-хэш-ссылки в отчётах волны разрешаются, кроме `0d1811f7`
  (см. HIGH-2); прочие неразрешимые 8-хэш-токены - размеры файлов и
  USB-ID, не коммиты.

## Вердикт

Код волны 28 не содержит critical/high-дефектов: единственные
изменения (`g710.rs` - формат, `corpus.rs` - тест) безопасны и
воспроизводятся. Но доказательная база волны содержит два
недостоверных утверждения (HIGH-1: ложный вердикт `clippy`;
HIGH-2: отчёт о живом доказательстве с несуществующим коммитом и
противоречивными значениями) и несогласованные состояния приёмки
(MEDIUM-1..3). До исправления `0.1-desktop-gates.md` (строка Clippy),
`hw-g710-live-proof.md` (шапка и значения) и `acceptance.md`
(какой `dist\` канонический) нельзя принимать «гейты зелёные» и
«живое доказательство G710» как факты приёмки.
