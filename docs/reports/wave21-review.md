# Ревью волны 21 (`9b69985a`, ветка `wave22/w5`, 28.12.2026)

Под вердиктом: 7 коммитов между `f05adf59` (волна 20) и
`9b69985a` (волна 21): `500877f2` camera-review-fixes,
`7f67fdcc` acceptance-honest, `1a59e2a2` review-wave20,
`d8f27873` receiver-pair-plan, `4181d8ae` demo-script-fix,
`9fee639c` lgs-plan-fix, `550b2593` release-script-fix.
Код в этом обзоре не менялся.

## Вердикт: критических и новых высокорисковых находок нет

Волна 21 - фиксы и документация: 3 коммита меняют код
(`9fee639c` `lgs_plan`, `d8f27873` `pairing/plan`, `500877f2`
тест `openlogi-camera`), 2 - скрипты (`4181d8ae`
`demo-dry-run.cmd`, `550b2593` `build-release.cmd`), 2 -
документация (`7f67fdcc` `acceptance/72h-J-w6`, `1a59e2a2`
`wave20-review`). Каждый коммит маленький, со своим отчётом и
разделом `## Откат`.

## Проверено на дереве (`D:\work\gearport\cargo-msvc.cmd`)

| Команда | Результат |
|---|---|
| `check -p gearport-migrate -p openlogi-device` | EXIT 0 |
| `test -p gearport-migrate --lib` | 103/103 |
| `test -p openlogi-device pairing::plan` | 16/16 |
| `test -p openlogi-camera repeated_audio` | 1/1 |
| `clippy -p openlogi-device -p gearport-migrate --all-targets -- -D warnings` | красный; 17 ошибок, все в `gearport-migrate` (`convert.rs` 1, `plan.rs` 5, `sqlite_ro.rs` 11); `lgs_plan.rs` и `pairing/plan.rs` - 0; `openlogi-device` чист |
| `fmt --check` (`lgs_plan.rs` в `/tmp`, вне дерева) | до волны (`f05adf59`) - 17 «Diff in», после (`9b69985a`) - 16: не регрессия |

`demo-dry-run.log`: маскировка сработала - `C:\Users\...`
свёрнуты в `C:\Users\[MASKED]\...`, серийники приёмников
свёрнуты в `([MASKED], ...)`, `id=USB\...` тоже; код возврата
(`0/2`) проверяется.

## Что закрыто волной

- `9fee639c` `lgs-plan-fix`: построитель больше не выбрасывает
  6 одинаковых `profile.json#game-applets` - цель на апплет
  уникальна (`.../game-applets/{tag}`, где `tag` = префикс
  8 символов `sha256(appKey)`), цели DPI-режимов тоже
  (`dpi/{model}/{mode}`), плюс новая диагностика
  «дублирующиеся цели в плане» рядом с «дублирующиеся id».
  Закрывает находку 1 из `72h-H-w4` (HIGH 2 в `acceptance.md`).
  Проверено тестом `build_matches_real_lgs_shape` +
  `sandbox::apply` на живом профиле: `report.ok == true`,
  `failed` пуст, 5 записей/4 в песочнице.
- `d8f27873` `receiver-pair-plan`: чистый модуль
  `pairing::plan` (`PlanStep`, `ReceiverPairingPlan`,
  `ReceiverSimulator`) поверх существующего энкодера
  `ReceiverRequest`; новые байты не изобретает, симулятор
  сверяет только порядок и семейство. 16 тестов зелёные.
- `4181d8ae` + `550b2593`: маскировка секретов в демо-логе и
  честный отчёт `build-release.log` с `RC=`-проверкой.
- `7f67fdcc` + `1a59e2a2`: `acceptance.md` переписан честно -
  красные гейты `fmt` (112 блоков) и `clippy` (28 ошибок
  `gearport-migrate`) задокументированы как факт, а не
  обещание.

## Новые находки

Существенных нет. Зафиксировано для честности:

1. Красные гейты `fmt`/`clippy` (`gearport-migrate`) -
   пред-существующий долг (волны 11-16), волна 21 его не
   усугубила: в новые файлы (`lgs_plan.rs`, `pairing/plan.rs`)
   0 clippy-ошибок, fmt-диффы `lgs_plan.rs` даже уменьшились
   (17 -> 16).
2. `ReceiverSimulator` - модель, не живое устройство:
   байт-в-байт против реального приёмника (G710, `encode_*`)
   по-прежнему не сверен - остаётся в `acceptance.md` §5.
3. `9fee639c`: `ReceiverRequest` получил `Clone` только ради
   `*request` в `ReceiverSimulator::accept` - безопасно, но
   это расширение публичной поверхности крейта без
   Потребителя вне тестов; сам модуль `plan` пока никем не
   потребляется (реэкспорт + тесты) - кандидат на связание с
   `run_pairing`/CLI в следующей волне.
4. `4181d8ae`: `%LOG%.tmp` не удаляется, если PowerShell
   `ReadAllText`/`AppendAllText` упадёт (ветка `del` внутри
   той же `powershell -Command` не выполнится) - косметика.

## Рекомендация

- Волна 21 может идти дальше; гейты `fmt`/`clippy` - отдельный
  план-ревью долг, не волна 21.
- Focus по `acceptance.md` §6: живые проверки G502 X / G710
  (нужен USBPcap), MSI-gate (`OpenLogi.wxs:166`), диагностика
  высокого риска (`wave18`).

## Откат

`git revert 9fee639c d8f27873 4181d8ae 550b2593` (код и
скрипты); `git revert 7f67fdcc 1a59e2a2` (доки); этот файл
удалить - `git rm docs/reports/wave21-review.md` и
`git commit -m 'Revert "wave22: review-wave21"'`.
