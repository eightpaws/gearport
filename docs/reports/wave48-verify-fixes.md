# Волна 48 - независимая проверка фиксов волн 46/47

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w5`,
ветка `wave48/w5`, HEAD `d3eb6858`. Код не изменялся.

Предмет проверки (коммиты фиксов, все - потомки `3c8fd49d`):

| Фикс | Коммит | Область |
|---|---|---|
| F-1 `migrate convert --out` | `3c8f5e44` (`wave47/w1`) | `gearport-migrate::sandbox`, `cmd/migrate.rs` |
| Overflow `decode_gkey_mapping` | `98b4ce5e` (`wave47/w2`) | `gearport-legacy::mapping` |
| Guard journal HIGH-1/HIGH-2/F-4 | `c0b714a1` (`wave47/w3`) | `gearport-guard::apply`, `cmd/guard.rs` |
| CLI receiver/light F-2/F-3 | `25bd6ff5` (`wave47/w4`) | `cmd/receiver.rs`, `cmd/light.rs` |

## Методика

1. Целостность HEAD: все шесть изменённых фиксами файлов побайтово
   совпадают с версиями своих фикс-коммитов (`git diff <фикс> HEAD -- <файл>`
   пуст для всех; `git merge-base --is-ancestor` - все четыре в HEAD).
   Последующие merges волны 47 в эти файлы не входили.
2. Тесты и статические проверки - только `D:\work\gearport\cargo-msvc.cmd`
   (rustc 1.101.0, `stable-x86_64-pc-windows-msvc`, MSVC BuildTools 2022).
3. Воспроизводство старых багов: временный detached worktree на `3c8fd49d`
   (родитель всех четырёх фиксов), воспроизводящие тесты добавлены внутри
   этого временного worktree (вне зоны репозитория), после проверки
   worktree удалён (`git worktree remove`).
4. Проверка «ложности» тестов: каждый новый тест прогнан на старом коде
   (где применимо) и inspect-нут на содержательность утверждений.

## Сводка

| Фикс | Код исправлен | Тест покрывает баг | Регрессия | Вердикт |
|---|---|---|---|---|
| F-1 sandbox | да | да (репро на старом) | нет | accept, 2 наблюдения |
| Legacy overflow | да | да (репро на старом) | нет | accept |
| Guard journal | да | да (репро на старом) | fmt (наблюдение 1) | accept, 3 наблюдения |
| Receiver/light | да | да (репро на старом) | нет | accept |

## F-1 (HIGH): `migrate convert --out` обходил проверку конфиг-каталогов

Исправление: `sandbox::path_escapes_real_config_dirs` - сравнение через
`normalized_path` (канонизация самого глубокого существующего предка +
хвост, снятие `\\?\`-префикса, нижний регистр) и `paths_overlap`
(пересечение в обе стороны); `run_convert` получает отказ через неё,
коды выхода (0/2) не изменились. Шов `run_convert_with_forbidden` -
по образцу `ensure_sandbox`.

Репро на старом коде (3c8fd49d, тест `w48_repro_f1_accepts_out_into_real_config_dir`
в временном worktree, фейковый `LOCALAPPDATA` с каталогом `LGHUB`):

- прямой путь `<local>\LGHUB\gearport-config.toml`: старый `run_convert`
  вернул код 0, файл записан (запись в «реальный» конфиг-каталог принята);
- `..`-ход `<local>\LGHUB\..\LGHUB\evil.toml`: код 0, файл записан;
- механика обхода: `real_config_dirs()` возвращает канонические пути
  с `\\?\`-префиксом (`canonicalize`), а обычный (не-verbatim) путь
  никогда не `starts_with` для верbatim-пути - эмпирически
  `Path::new("C:\\Windows\\evil.toml").starts_with("\\\\?\\C:\\Windows")
  == false`. Старая проверка мертва для ВСЕХ обычных путей на Windows,
  т.е. уязвимость шире заявленной.

Уточнение к тексту бага (`bugs-wave46-1-cli.md`): тезис «компонент
`..` ломает совпадение `starts_with`» на текущем тулчейне (1.101)
не воспроизводится - `Path::starts_with` посимвольно-компонентный,
и `LGHUB\..\LGHUB\evil.toml`.starts_with(`LGHUB`) == true (проверено
отдельной пробой). Реальные обходы на этом тулчейне: (а) мёртвая
проверка из-за `\\?\`-префикса (см. выше), (б) регистр
(`c:\users\...` != `C:\Users\...`, == false, проверено), (в) 8.3-форма.
Вывод отчёта (уязвимость реальна) верен, один заявленный механизм -
неточен; фикс закрывает все три.

Тесты (все зелёные): `convert_run_rejects_out_path_names_real_config_dir`
(прямой путь, `..`-ход, uppercase-регистр, внешний путь - код 2 и файл
НЕ создан для первых трёх; код 0 и файл создан для внешнего),
`path_check_catches_dotdot_and_missing_ancestor`,
`path_check_is_case_insensitive_on_windows`,
`path_check_catches_symlink_escape`.

Замечание: `path_check_catches_symlink_escape` на этой машине НЕ
срабатывает - `symlink_dir` отказывает без прав (os error 1314),
тест печатает «пропуск» и выходит Ok. Тест вален по записи (на
хосте с правами он проверяет обход), но на этой машине симлинк-ветка
фикса не продемонстрирована (механизм `normalized_path` канонизирует
и симлинк-хвост - по чтению кода).

Регрессий нет: `gearport-migrate` 128+5 зелёные, `openlogi-cli` 451
зелёные; `ensure_sandbox`/`apply_sandbox` не тронуты.

## Overflow (Находка 1, High): `decode_gkey_mapping`

Исправление: ключ - `u8::try_from(index).ok().and_then(|k| k.checked_add(1))`,
при невозможности нумерации - `LegacyError::BadLength { expected: 12,
got: payload.len() }` (тот же класс, что и для существующих нарушений
длины; страж `encode_gkey_mapping` отклоняет таблицы > GKEY_COUNT).

Репро на старом коде (3c8fd49d, тест `w48_repro_overflow_at_index_255`):
256 записей (512 байт) - `panicked at 'attempt to add with overflow'`
в debug-сборке (`key = 255`, `key + 1`); в release - тихое заворот
в `key = 0` (по коду). Новый тест `rejects_at_index_255_instead_of_overflowing_the_key`
на старом коде паникует (т.е. покрывает баг), на новом - получает
`BadLength`. Граничные тесты: `accepts_index_254_with_key_255`
(255 записей, `key() == 255`), `remap_table_from_usages_rejects_more_than_255_usages`
(256 usage - та же ошибка, путь `g710 remap`/`G710Request::Remap`
без паники внутри `spawn_blocking`).

Соседняя арифметика (`events.rs`, `led.rs`, `control.rs`, `encode.rs`) -
согласен с отчётом: единственное место переполнения в `mapping.rs`
закрыто; сдвиги `<< 4` маскируются, `layer` валидирован 1..=3.

Регрессий нет: `gearport-legacy` 126+5+6+6+3 = 146 тестов, 0 failed,
2 ignored (как прежде); `fully_random_ids_and_payloads_never_panic`
и `corrupted_documented_records_never_panic` зелёные.

## Guard journal (HIGH-1, HIGH-2, F-4)

Исправление: `plan_policy` (только чтение, журнал строится целиком,
реестр не пишется) + `commit_policy` (запись); `apply_confirmed`:
снимок -> журнал НА ДИСК (атомарно, `save` = temp + rename) -> запись
реестра; сбой записи журнала - реестр не тронут; сбой записи реестра -
ошибка ведёт к `rollback` по уже записанному журналу. CLI-интерфейс
(флаги, подкоманды) не изменён.

Репро на старом коде (3c8fd49d, тесты `w48_repro_high1_*`,
`w48_repro_high2_*` в временном worktree):

- HIGH-1: `apply_policy` с падающим на втором `set` бэкендом - реестр
  уже частично изменён, `ApplyError.journal` в старом CLI теряется
  (`map_err(|error| anyhow!("применение прервано: {error}"))` - поле
  не показывается и не пишется), `write_journal` до сбоя не доходит;
- HIGH-2/F-4: старый порядок - `apply_policy` (пишет реестр) ->
  `write_journal`; при недоступных `%PROGRAMDATA%`/`%LOCALAPPDATA%`
  команда падает, реестр уже переписан, на диске ничего (журнал только
  в RAM).

Тесты (все зелёные, содержательные - утверждения о порядке, сбоях и
состоянии, а не «вызов не упал»):

- `gearport-guard`: `plan_read_failure_produces_no_journal` (сбой `get`
  -> ошибка, бэкенд не меняется), `commit_failure_midway_is_rolled_back_from_earlier_journal`
  (сбой на втором `set` -> откат по раннему журналу -> EXACT);
- `openlogi-cli`: `journal_write_failure_leaves_registry_untouched`
  (пустой список кандидатов: `set` не вызван ни разу), `partial_apply_failure_points_at_written_journal`
  (ошибка содержит `rollback`+путь журнала, журнал на диске полон,
  откат возвращает «нет»), `apply_confirmed_then_rollback_restores_exact_snapshot`
  (полный цикл + повторный apply + EXACT-откат), `journal_save_is_atomic_temp_then_rename`
  (после `save` нет временного файла, перезапись работает).

Наблюдения (не блокирующие):

1. **fmt-регрессия**: `c0b714a1` ввёл неотформатированный тестовый код -
   `cargo fmt --all -- --check` на HEAD даёт 8 диффов
   (`gearport-guard/src/apply.rs` x3: 286, 296, 320;
   `openlogi-cli/src/cmd/guard.rs` x5: 795, 809, 850, 857, 941);
   дерево до фикса (`3c8fd49d`) было fmt-чистым (проверено), и все 8
   диффов присутствуют уже в `c0b714a1`. CI-задача `rustfmt`
   (`cargo fmt --all -- --check`) на этом дереве упадёт. Отчёт фикса
   заявлял только clippy (clippy - чист, проверено). По условию задачи
   код не изменялся.
2. `previous` в post-apply `StatusView` теперь читается из бэкенда
   ПОСЛЕ коммита (`backend.get(...).ok().flatten()`) - после успешного
   apply `previous == target`, старый код брал снимок ДО записи из
   журнала; комментарий в коде («то, что записал get до записи») не
   соответствует коду. Косметика вывода, тестов на это нет.
3. Не заявлено и не закрыто (соответствует приоритетам аудита):
   MED-2 (второй apply перезаписывает журнал - снимок фиксирует
   промежуточное состояние) и MED-4 (`get`-ошибки глотаются
   `.ok().flatten()` в `status`/`before`).

Регрессий нет: `gearport-guard` 19 + `openlogi-cli` 451 зелёные;
`write_journal` вызывается единственным местом (`apply_confirmed`),
dry-run журнал не пишет (как прежде).

## Receiver/light (F-2, F-3)

F-2: `bolt_address` - очистка по символам (`chars().filter`), затем
`clean.len() != 12` (байты), затем `is_ascii() && bytes().all(is_ascii_hexdigit)`
до байтовых срезов; тот же класс именованных ошибок. Репро на старом
коде (3c8fd49d, тест `w48_repro_f2_panic_on_mixed_input`): 12-байтный
ввод `a` + 5×`у` + `b` - `panicked: end byte index 2 is not a char
boundary; it is inside 'у' (bytes 1..3 of string)` (receiver.rs:791) -
в точности как в `bugs-wave46-1-cli.md` (probe3). Новые тесты
(3): валидные формы (`aabbccddeeff`, `AA:BB:...`, `aa:bb:...`,
`aa bb ...`), F-2-репро, 11/13 символов, пустая строка, гомоглифы
`а/е/і/о`, не-hex `g`, цитирование ввода в ошибке - все зелёные.
Новый код на том же вводе даёт именованную ошибку, паника
недостижима (проверено прогоном).

F-3: `light list` получил `ListArgs` (`--include-private`,
`--redact-serial`, `conflicts_with` - проверено clap-ом), источник
политики - единый `SerialPolicy` (единственное определение в
`cmd/devices.rs:72`, grep по `crates/` подтверждает); `list_identity`:
по умолчанию `(private)`, `<redacted>`, либо значение. `identity`
печатается единственным местом (`list`, строка 272); `detect/status/plan/apply`
- только имя/VID:PID/usage. Матчер `select()` - ввод пользователя,
не печать. Репро не требуется (поведенческая дыра, не паника):
старый код печатал `address.identity` открыто (подтверждается
диффом `25bd6ff5`).

Регрессий нет: `openlogi-cli` 451 зелёные; `light list` без флагов
работает как прежде (обратная совместимость CLI).

## Прогоны (только `D:\work\gearport\cargo-msvc.cmd`, из корня w5)

- `test -p gearport-legacy`: 146 тестов (126+5+6+6+3), 0 failed, 2 ignored;
- `test -p gearport-guard`: 19 passed, 0 failed;
- `test -p gearport-migrate`: 133 (128+5), 0 failed;
- `test -p openlogi-cli`: 451 passed, 0 failed (база волны 46 - 441,
  +10 новых: 3 receiver, 2 light, 4 guard, 1 migrate);
- `clippy -p gearport-legacy -p gearport-guard -p gearport-migrate
  -p openlogi-cli --all-targets -- -D warnings`: чисто;
- `fmt --all -- --check`: 8 диффов (все в файлах `c0b714a1`; см.
  наблюдение 1);
- старый код: временный worktree `3c8fd49d`, все четыре бага
  воспроизведены (тексты паник/отказов - выше), worktree удалён после
  проверки.

## Вердикт

Все четыре фикса волны 47 подтверждены: код исправлен по настоящий
(файлы HEAD == фикс-коммиты), тесты реально покрывают баги (старый
код воспроизводит их на тех же входах), функциональных регрессий не
найдено. Два не блокирующих наблюдения: fmt-регрессия в `c0b714a1`
(задача CI `rustfmt` на этом дереве упадёт - чинить отдельным
коммитом вне зоны этой проверки) и симлинк-тесты, не срабатывающие
без прав на симлинки (на этой машине). `tools/sandbox_apply.py`
(Python-двойник) не менялся с волны 6 и в фикс не входил - как
заявлено в отчёте `wave47-fix-migrate-sandbox.md`.
