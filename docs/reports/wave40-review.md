# Ревью волны 40 (смержено в b9da9769)

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w3`,
ветка `wave41/w3`. Базовый коммит волны: `04c01084` (merge wave39:
wave39/w9); хед волны 40: `b9da9769` (merge wave40: wave40/w8).
Проверка: только `D:\work\gearport\cargo-msvc.cmd` (cargo 1.101.0,
`stable-x86_64-pc-windows-msvc`, подтверждено `cargo --version`).

Зона ревью (8 коммитов волны, все мержи `wave40/w1..w8` = ровно эти
коммиты, без посторонних изменений):

| Коммит | Задача | Файлы |
|---|---|---|
| `b555eb87` | optionsplus-live-check | `gearport-migrate` тесты + отчёт |
| `97d14b73` | workspace-tests | отчёт |
| `efd02280` | demo-0.1.0 | `scripts/demo-dry-run.cmd`, лог, отчёт |
| `0ded9233` | advice-20 | `gearport-advice` данные + гейт + отчёт |
| `137beb33` | legacy-spec-advance | `gearport-legacy` досье + фикстура + отчёт |
| `c314b841` | ui-light-keypad | `gearport-desktop` unified/inspector + отчёт |
| `7ffbad3d` | litra-keypad-3 | `gearport-cli` `light detect` + отчёт |
| `81baffe5` | review wave39 | отчёт |

## Итог

**Critical: не найдено.** Паник, потери данных и регрессий в коде
волны 40 нет: все команды read-only, деструктивных путей нет, демо-
поверхность сузила (убрала `guard apply`/`migrate live`/`migrate plan`
из демонстрации), тесты волны зелёные.

**High: 1** - `gearport light detect --vid/--pid`: документация и
отчёт обещают десятичные ID и `0x`-префикс, реализация принимает
только голую шестнадцатерицу, а десятичный ввод молча
интерпретируется как шестнадцатерица (см. H-1).

Medium/Low — устаревшее утверждение в демо-отчёте (M-1) и косметика
(L-1..L-5).

## H-1. `light detect`: ложное обещание парсера и молчаливо
неверный разбор (HIGH)

`crates/gearport-cli/src/cmd/light.rs:39-50` (коммит `7ffbad3d`):

- докстринг `DetectArgs.vid/pid`: «(hex or decimal)»;
- докстринг `parse_hex_u16`: «hexadecimal (`c900`), with an optional
  `0x` prefix, or plain decimal»;
- отчёт `0.1.0-litra-keypad-3.md` §4: «`--vid/--pid` принимают
  шестнадцатеричные (`c900`, `046d`) и десятичные USB-идентификаторы».

Фактически `parse_hex_u16` = `u16::from_str_radix(text.trim(), 16)`:
`0x`-префикс не принимается, а десятичные цифры молча трактуются как
шестнадцатерица. Живой прогон (работает, только чтение):

```
> gearport light detect --vid 0x046d --pid 0xc900
error: '0x046d' is not a valid hexadecimal USB id        (RC=2)
> gearport light detect --vid 1133 --pid 1024
046d... нет: '1133:1024 - не опознано ни одной семьёй'    (RC=0)
   ^ 1133 разобран как 0x1133, а не 0x046d - тихий неверный вердикт
> gearport light detect --vid 1133 --pid 51456
error: '51456' is not a valid hexadecimal USB id:
       number too large to fit in target type             (RC=2)
   ^ 51456 - это десятичное 0xC900, но ошибка вводит в заблуждение
```

Влияние: пользователь, введший десятичный VID/PID (что документация
разрешает), получает либо молча неверный «вердикта нет» (RC=0), либо
вводящую в заблуждение ошибку. Команда read-only, данные не теряются,
поэтому не critical; но это ложное утверждение в docs/отчёте + молча
неверный результат новой пользовательской команды - high.

Рекомендация (не выполнялась - по заданию код не менялся): либо
реализовать `0x`-префикс и десятичный разбор, как обещано, либо
привести докстринги, help-текст и отчёт к «только шестнадцатерица без
префикса».

## M-1. `0.1.0-demo.md`: «Отдельной команды `light detect` в CLI нет» -
неверно на хede волны (MEDIUM)

`docs/reports/0.1.0-demo.md` (коммит `efd02280`) утверждает: «Отдельной
команды `light detect` в CLI нет; `list` и есть детекция». На момент
прогона (база `04c01084`) это было правдой, но в той же волне
`7ffbad3d` добавил `gearport light detect` (подтверждено: команда
существует, `light --help` её печатает, живой прогон верен). На хede
волны 40 утверждение отчёта ложно. Дополнительно: сам
`scripts/demo-dry-run.cmd` новую команду не покрывает - `light detect`
не попал ни в один шаг демо (покрыт только тестами и живым прогоном в
`0.1.0-litra-keypad-3.md`).

## L-1..L-5 (низкая серьёзность)

- L-1. `detect()`-докстринг: «A `DryRun` verdict ... prints a plan» -
  фактически печатается одна строка вердикта, не «план»; формулировка
  завышена.
- L-2. `scripts/demo-dry-run.cmd`: нет перевода строки в конце файла
  (`\ No newline at end of file`) - та же косметика, что и в волне 39
  у `windows-x64.yml`.
- L-3. Расхождение счётчика desktop-тестов между отчётами:
  `0.1.0-workspace-tests.md` (база `04c01084`) - 1017;
  `0.1.0-ui-light-keypad.md` - «1018 до волны + новые». Расхождение на 1
  тест, оба прогона зелёные; вероятно, разные типы таргетов в учёте.
- L-4. Leak-скан демо-скрипта (`Users\\[^\\\x5B\x22\x0d\x0a]`) покрывает
  только одинарный backslash: путь в JSON-эскейпах (`Users\\Anton`)
  или UNC-виде мимо него не попадёт. Для текущего демо (plain stdout,
  приватные значения подавлены) риски нет; скан - страховка, а не
  гарантия. Проверено эмпирически (PowerShell, тот же regex):
  `C:\Users\Anton\x` -> LEAK, `C:\Users\[MASKED]\x` -> чисто.
- L-5. `docs/reports/demo-dry-run.log` записан на пре-мердж базе
  `04c01084` (worktree w6), т.е. не покрывает хед волны 40; сам скрипт
  при этом валиден и прогоняется (RC=0 на всех шагах).

## Что проверено и чем

1. **Состав волны**: `git diff 04c01084 HEAD --stat` - 29 файлов, все в
   зоне ревью; `Cargo.lock` +1 строка (`gearport-device-registry` в
   зависимостях `gearport-cli`) - единственное изменение вне кода/отчётов.

2. **Тесты (все прогнаны через `D:\work\gearport\cargo-msvc.cmd`, всё
   зелёное)**:
   - `test -p gearport-cli -p gearport-device-registry`: 423 + 38
     passed, 0 failed (423 = 420 существующих + 3 новых волны:
     `light_detect_parses_and_needs_both_ids_together`,
     `detect_lines_carry_the_registry_verdict_and_nothing_invented`,
     `a_keypad_row_keeps_the_registry_numpad_kind` - сходится с
     отчётом `0.1.0-litra-keypad-3.md`);
   - `test -p gearport-legacy`: lib 120 (115 + 5 новых),
     `--test fixture_evidence` 6/6, `replay` 3/3, `g710_live`
     ignored (live-гейт);
   - `test -p gearport-migrate`: 125 (122 + 3 новых) - сходится с
     `0.1.0-workspace-tests.md` (122 на базе);
   - `test -p gearport-advice`: 17, включая `content_coverage_gate`
     с новым гейтом `MIN_ITEMS_PER_DEVICE = 20`;
   - `test -p gearport-desktop`: **1020 passed, 0 failed** - подтверждает
     цифры `0.1.0-ui-light-keypad.md`;
   - `gearport-qa`/`gearport-device` волна 40 не трогала, их прогоны
     из `0.1.0-workspace-tests.md` не перепроверялись (вне зоны).

3. **Clippy/fmt по изменённым крейтам**:
   `clippy -p gearport-legacy -p gearport-migrate -p gearport-advice
   --all-targets -- -D warnings` - 0;
   `clippy -p gearport-cli --all-targets -- -D warnings` - 0;
   `fmt -p gearport-cli -p gearport-legacy -p gearport-migrate
   -p gearport-advice -p gearport-desktop -- --check` - без диффов.

4. **Живой прогон CLI (только чтение, сборка `build -p gearport
   --bin gearport`, 8.78s)**:
   - `light list` -> `No supported standalone lights found.`, RC=0
     (совпадает с утверждением скрипта и отчёта);
   - `light detect` (голый) -> `No recognized standalone lights found.`,
     RC=0;
   - `light detect --vid 046d --pid c900` -> `046d:c900 - Litra Glow
     (light) [illumination]`, RC=0; `--pid c901` -> Litra Beam
     [illumination]; `--pid c354` -> `MX Creative Keypad (keypad)
     [dry-run]` - всё как в `0.1.0-litra-keypad-3.md`;
   - `guard status --json` RC=0; `mic list --json` несёт
     `"private_suppressed": true` (контракт-скрипт выполнен);
   - `list` - серийники/ID подавлены (`(private)`);
   - `help g502x` - оф-лайн advice, RC=0;
   - `diag legacy --fixture fixtures\raw-hid\g710-001\records.json` -
     19/19 шагов, RC=0 (как в логе);
   - `battery health` - честный `unknown` («no agent reachable»,
     `device: —`), RC=0 - как заявлено в `0.1.0-demo.md`;
   - H-1 подтверждён живьём (три варианта ввода выше).

5. **Адвайс-данные (`0ded9233`)**: независимый подсчёт по
   `crates/gearport-advice/data/*.json` - common 20, g502x 21, g710
   20, c547 20, c310 21, mic-c310 20 - ровно как в таблице
   `0.1.0-advice-20.md`; данные вкомпилированы (`include_str!`), схема
   не менялась, гейт по 10 темам проходит.

6. **Досье `legacy-spec-advance` (`137beb33`)**: все четыре цитируемых
   источника фактов существуют и несут заявленное
   (`g600.rs`: 0xc24a, 0xf0, 0xf3-f5, 154 байта;
   `receiver.rs`: c537 Nano; `write/dpi.rs`: wpid 402c отказ
   `getSensorDpiList`; `inventory/tests/cache.rs`: G700/#757
   invalid-sub-id). Фикстура `legacy-0.1.0` осталась каркасной
   (0 cases, 0 steps): ни одного нового байта протокола - правило
   волны соблюдено. `confirmed`-зеркало и отказ `UnconfirmedDevice`
   не тронуты.

7. **UI (`c314b841`)**: `GROUP_ORDER` 7->9; `DeviceGroup` не
   потребляется нигде более (единственные потребители - `unified.rs` и
   `views.rs:section_heading`, рендер генерический); ключи заголовков
   `device.numpad`/`device.lighting` существуют в `[device]`-таблице
   `gearport-ui/locales/en.toml` (и ru), новых ключей i18n нет,
   `views.rs` не менялся; `group_for_record` - Numpad выделен в
   собственную секцию (намеренное изменение, закреплено тестами).

8. **Демо-скрипт (`efd02280`)**: маскирующий фильтр байт-в-байт прежний
   (`git diff` по строкам `replace` пуст); пост-чек рынка
   (`private_suppressed`) проходит; leak-скан по regex-анализу и
   эмпирическому прогону PowerShell не даёт ложных срабатываний на
   замаскированных путях и ловит немаскированные (см. L-4 про
   границу coverage). `TOTAL=7`/`n=2` сходится (6 шагов + сборка).

9. **`wave39-review.md` (`81baffe5`)**: прочитан; утверждения
   правдоподобны и перепроверяемы (версия тулчейна 1.101.0 совпала с
   `cargo --version`); сам является отчётом, кода не несёт.

## Вывод

Волна 40 не вносит critical-проблем. Единственный high - H-1
(`light detect`: ложные обещания парсера + молча неверный разбор
десятичного ввода); остальные находки - устаревшие/неточные утверждения
в отчётах и косметика. Рекомендация: починить `parse_hex_u16` или
привести документацию к факту (отдельным коммитом), обновить
`0.1.0-demo.md` (добавить `light detect` в поверхность демо), остальное
- по желанию.