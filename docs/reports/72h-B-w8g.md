# 72h-B-w8g: карта кода v7 - после волны 18

Дата: 28.12.2026. Ветка: `wave19/w8`, worktree `D:\work\gearport-wt\w8`.
База: `bacb76d7` (merge wave18: wave18/w8). Зона: `docs/`
(карта + отчёт), код не менялся.

## Что сделано

`docs/GEARPORT-CODE-MAP.md` обновлён с v6 до v7:

- Шапка: версия v7, хвост `bacb76d7`, ветка `wave19/w8`; объём
  410 020 строк Rust (было 409 094), 5 690 тест-атрибутов (было 5 672).
- Таблица крейтов: `gearport-cli` - 301 атрибут, 299/299 (свежий
  прогон), `gearport-device` - 891/891 (свежий прогон),
  `gearport-migrate` - 102 (код не менялся, 102/102 из `wave17-review`).
- Новый раздел 1.5 «Что нового после v6 (волны 17-18)»: волна 17
  (7 коммитов: `receiver slots`, `privacy-readonly-review`,
  `acceptance-map`, `lgs_plan`-правка, `devices`-правка,
  `autostart --plan`, карта v6) и волна 18 (7 коммитов:
  `receiver pair|unpair --dry-run` + `pairing::requests` в `pub`,
  приватность `devices --json` - имя микрофонного эндпоинта под
  `SerialPolicy`, `demo-dry-run` 4 -> 6 команд, `ui-inspector-plan`
  спека, сборка `gearport-desktop`, ревью, `72h-итог`).
- Раздел 3: ключевые файлы - `receiver.rs`, спека `ui-inspector-plan`,
  скрипты 7 шагов.
- Раздел 4: `pairing::requests` - публичный, CLI печатает через него.
- Раздел 5: статусы зон - менеджер ресиверов (слоты, `pair/unpair
  --dry-run`), инспектор (301 атрибут, приватность имени).
- Раздел 5.1: WP3 обновлён (волны 16-18).
- Раздел 7: статусы волн 17/18 расписаны по коммитам с слотами
  (проверено через `git branch --contains` и мерж-хвосты), волна 19.
- Раздел 8: свежие прогоны - `gearport-cli` 299/299,
  `gearport-device` 891/891, `tools/` 151/151; сводка 3 073 имён
  прогонов, 3 072 зелёных.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-cli --no-fail-fast`
  - 299 passed, 0 failed (28.12.2026, `wave19/w8`, `bacb76d7`).
- `D:\work\gearport\cargo-msvc.cmd test -p gearport-device --no-fail-fast`
  - 891 passed, 0 failed.
- `python -m unittest discover -s tools/tests` - 151 passed, OK.
- Статические счётчики (grep `#[test]`/`#[tokio::test]`/`#[gpui::test]`
  по `*.rs`): всего 5 690; `gearport-cli` - 301; `gearport-device` -
  891; `gearport-migrate` - 102; `tools/` - 151 (`def test_`).
- Строки Rust: `find crates xtask -name '*.rs' | xargs cat | wc -l` =
  410 020.
- Арифметика сводки пересчитана: 299+891+1 883 = 3 073 имени прогонов;
  3 072 зелёных (единственное падение - `gearport-desktop`,
  не волновое, воспроизводится на чистом `HEAD`).
- Отсутствия в волнах 17/18 проверены по `git log --oneline`
  (`7a859b05..bacb76d7`): 7 коммитов волны 17 + 7 коммитов волны 18 +
  мержи.

## Границы

- Код не менялся (только `docs/`).
- Красные гейты `fmt`/`clippy` (долг волн 15-17, `wave17-review`
  HIGH-1/HIGH-2) - вне зоны этой задачи.
- Живой `receiver pair`/`unpair` (отправка в устройство) - не сделано,
  зафиксировано в карте как следующий шаг.

## Коммит

`wave19: code-map-v7`: `docs/GEARPORT-CODE-MAP.md` (v6 -> v7) +
`docs/reports/72h-B-w8g.md`.