# Wave29 - ревю: ветка `wave30/w5`, режим read-only

Дата ревю: 28.12.2026 (RTZ 2, UTC+03). Worktree: `D:\work\gearport-wt\w5`,
ветка `wave30/w5`, HEAD `b9cb5262` (merge wave29: wave29/w8).

Область ревю - 8 коммитов волны 29 (`55c981aa..b9cb5262`, 17 файлов,
+1077/-190):

| Коммит | Тема | Что тронуто |
|---|---|---|
| `5bf77391` | final-gates | 7 файлов кода (формат/линты) + `0.1-final-gates.md` |
| `072a525b` | ui-inspector-import-shots | `ui-0.1-import.png` (32552 B), `ui-0.1-inspector.png` (68084 B), `ui-screenshots.md` |
| `809c04dc` | review-wave28 | `wave28-review.md` (189 строк) |
| `dd9cd700` | readme-0.1 | `README-GEARPORT.md` (281), `0.1-readme.md` |
| `cf5bfd44` | review-wave29-pre | `0.1-doc-audit.md` |
| `c4ad84e0` | leak-scan-final | `leak-scan-final.md` (176) |
| `00cca9ce` | live-final | `hw-final-live.md` (99) |
| `b9cb5262` | merge wave29: wave29/w8 | - |

Инструментарий: только `D:\work\gearport\cargo-msvc.cmd` (MSVC,
`stable-x86_64-pc-windows-msvc`). Код не менялся; правки только в этом
файле.

## Итог

- CRITICAL: не найдено.
- HIGH: 4 (см. ниже); все - класс «отчёты/вердикты», не код.
- MEDIUM: 4 (наблюдения, не блокирующие).

Код волны 29 не содержит дефектов: 7 файлов - чистый формат/линт-енаблмент
(аудит ниже), все гейты на объединённом дереве зелёные у меня в прогоне.
Но доказательная база повторила ошибку, зафиксированную в ревю волны 28
(HIGH-1): `0.1-final-gates.md` записал зелёным тест-сьют, который
красный, и не исправил два HIGH многословной давности.

## HIGH-1: `5bf77391` (final-gates) - ложный вердикт про
`test -p gearport-agent`, сьют красный на HEAD

`0.1-final-gates.md` §3, строка таблицы:

> | 42 | `test -p gearport-agent` |

Факт, прогон этой ревю на `b9cb5262`:

```
cargo-msvc.cmd test -p gearport-agent
test result: FAILED. 91 passed; 4 failed; 0 ignored; 0 measured
```

Падения (все `tray_model::tests::controls::*`):

- `a_change_that_did_not_take_says_why_once` (`tests.rs:1272`):
  left `"Not saved: this connection has its own value. Change it in
  Gearport."` != right `"… Change it in Gearport."`;
- `a_online_mouse_checks_the_dpi_it_reads_back_and_the_saved_one_until_then`
  и `an_offline_mouse_changes_the_dpi_and_wheel_it_gets_at_reconnect`
  (`tests.rs:642`): `no "Managed by Gearport" in [...]`;
- `a_keyboard_change_shows_at_once_and_greys_out_offline`
  (`tests.rs:1017`): тот же фильтр `"Managed by Gearport"`.

Корень - одна причина: `crates/gearport-ui/locales/en.toml:1075`
(`change_link_override`) переименован в «Gearport» коммитом `b93d9976`
(wave2: wp0-brand), а `tray_model/tests.rs` до сих пор ожидает
«Gearport» (`642`, `1017`, `1272`, `1274`). Волна 29 `tray_model` не
трогала - сьют красный и до неё; но `0.1-final-gates.md` записал
«42 passed / зелёно», чего невозможно ни по числу (95 тестов в
`--bin gearport-agent`), ни по результату. Это та же ошибка, что
HIGH-1 ревю wave28 (ложный вердикт `clippy`), только в другом
гейте. Числа `0.1-final-gates.md` §3 в целом недостоверны:
`gearport-agent-core` заявлен как 126, фактически 961; `gearport-desktop`
- 962, совпадает.

Рекомендация: считать строку «42 / `test -p gearport-agent`» в
`0.1-final-gates.md` недостоверной; до приёмки либо починить ожидания
тестов (замена «Gearport» на «Gearport» в `tray_model/tests.rs`), либо
переписать отчёт. До этого «гейты зелёные»=False.

## HIGH-2 (перенос из wave28): `hw-g710-live-proof.md:4` - несуществующий
коммит `0d1811f7`

Ветка `wave28/w3` в шапке отчёта указана как `0d1811f7`;
`git cat-file -t 0d1811f7` - `fatal: Not a valid object name`;
`git branch -r --contains 034b5e72` - 0 (не в origin). Отчёт
непригоден как доказательство живого G710. В волне 29 файл не
трогался (проверено: `git log 55c981aa..b9cb5262 -- <файл>` - пусто).

## HIGH-3 (перенос из wave28): `0.1-desktop-gates.md:38` - «Clippy …
exit 0»

Строка недостоверна для коммита `7ed6fb70` (ревю wave28 доказало
RC=101, 11 ошибок). Сам долг закрыт в `5bf77391`: мой прогон
`clippy --workspace --all-targets -- -D warnings` на `b9cb5262` даёт
RC 0 (единственные предупреждения - манифест-варнинги). Но строка
отчёта по-прежнему утверждает недостоверное для своего коммита;
исправить или аннотировать.

## HIGH-4 (процессный риск, F17; раскрыт в `leak-scan-final.md`)

Серийник реального приёмника (`9F13…FE`, в отчётах маскирован),
`%TEMP%`-путь и VID/PID живут в трекаемых файлах (например,
`docs/reports/hw-live-devices-priv.json`, добавлен `0f7ff614`,
волна 25). Проверка этой ревю: `git branch -r --contains 0f7ff614` -
0, `git branch -r --contains 034b5e72` - 0; `origin` =
`github.com/eightpaws/gearport` (публичный). Т.е. в remote история
не попал, но ЛЮБОЙ пуш текущих волн унесёт серийник в публичный
репозиторий. До решения мейнтейнера (F17) пуш волн 25-30
блокировать; альтернатива - `git filter-repo`/переписывание файлов
перед пушем.

## MEDIUM (не блокируют, зафиксировать)

1. `0.1-final-gates.md` §1: «проверил и отформатировал только два
   файла» - далее перечислены ТРИ (`mock_agent.rs`, `server.rs`,
   `migrate.rs`). Мелкая, но та же порода, что HIGH-1.
2. `ui-screenshots.md` (и цитата PNG в `wave28-review.md`):
   «Lightspeed receiver `046dc547`» - должно быть `046d:c547`
   (слитое VID:PID).
3. `hw-final-live.md` - LIVE-отчёт принят как есть (аппаратура вне
   зоны ревю). Внутренняя согласованность в порядке: слот 0 и
   `lghub_agent` держит приёмник - та же картина, что в волнах 26-28;
   13 capture-endpoints = 2+8+3; все ссылки в отчёте
   разрешаются.
4. Красный `gearport-agent` - долг не волны 29 (живёт с `b93d9976`),
   но волна 29 пометила его зелёным; нельзя принимать строку
   `0.1-final-gates.md` по остальным пунктам без прогона.

## Аудит кода волны (7 файлов, `5bf77391`) - безопасно

- `migrate.rs`, `inspector.rs` - чистый формат/ор-паттерны.
- `mock_agent.rs`, `server.rs` - порядок импортов.
- `app.rs` - перенос `StateEvent::InspectorChanged => true` в первую
  ветку `match`: матчи исчерпывающие, без `_`, порядок ветвей на
  семантику не влияет.
- `views.rs` - вынос `device_list_trailing`; `receiver_row` теперь
  принимает `&Entity` и клонирует только где нужно (`(*view).clone()`);
  `record_key`/`details_view` переехали в хелпер, вызывающий код
  не изменился.
- `import_wizard.rs` - объединение ветвей `Op::Apply | Op::Verify |
  Op::Rollback` (поведение прежнее, `refresh_status` на месте);
  `parse_plan`/`MigrateSource` - по значению (`MigrateSource: Copy`,
  derive); `.when(selected, Button::primary)` - метод
  `ButtonVariants`, существующий прецедент `flow/pairing.rs:566`.

## Проверено и зелёное (воспроизводимо, `D:\work\gearport\cargo-msvc.cmd`)

- `check --workspace` - RC 0 (21 с; манифест-варнинги - как всегда).
- `fmt --all -- --check` - RC 0.
- `clippy --workspace --all-targets -- -D warnings` - RC 0 (1 м 00 с;
  только манифест-варнинги) - подтверждает фикс `5bf77391`.
- `test -p gearport-agent-core` - 961 passed, 0 failed.
- `test -p gearport-desktop` - 962 passed, 0 failed (совпадает с
  числом в `wave28-review.md`).
- `test -p gearport-agent --lib` - 0 тестов (тесты в `--bin`).
- `test -p gearport-agent` - 91 passed, 4 FAILED (HIGH-1).
- README-ссылки существуют: `docs/specs/migrate-contract.md`,
  `scripts/build-release.cmd`, `docs/reports/ui-acceptance-checklist.md`;
  «внутренняя версия 0.1.0, рабочее имя 0.1» соответствует
  `Cargo.toml` (`version = "0.1.0"`).
- `git ls-files docs/reports/ | grep -i priv` - `hw-live-devices-priv.json`
  в индексе (см. HIGH-4); на любой remote-ветки не состоит.

## Вердикт

Код волны 29 чист и безопасен; все гейты компилятора/формата/линтов
зелёные и подтверждены моим прогоном.НО доказательная база волны
недостоверна в одном новом месте (HIGH-1: ложно-зелёный
`test -p gearport-agent`, сьют на HEAD красный) и не исправила два
переноса из ревю wave28 (HIGH-2, HIGH-3). Плюс процессный HIGH-4
(серийник в трекаемых файлах, пуш блокировать до решения F17).
До исправления HIGH-1..3 и решения F17 «гейты зелёные» и «живое
доказательство» нельзя принимать как факты приёмки.