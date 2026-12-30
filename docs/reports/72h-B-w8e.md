# 72h-B-w8e: карта кода v5 после волны 14 (WP-документация)

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w8`, ветка
`wave15/w8` (база `ad9b0ff2` - merge `wave14: wave14/w10`).
Зона: `docs/GEARPORT-CODE-MAP.md`, этот отчёт. Код не менялся.

## Что сделано

`docs/GEARPORT-CODE-MAP.md` обновлён с v4 (срез `09807d86`) до v5
(срез `ad9b0ff2`):

1. **Объём**: 24 крейта + xtask, 406 910 строк Rust (было 404 242),
   5 635 тест-атрибутов (было 5 588).
2. **Таблица крейтов** - свежие строки/атрибуты/прогоны для
   изменений волн 13-14: `gearport-device` 59 792/884 (`slots.rs` -
   `list_receiver_slots`, API-заготовка), `gearport-cli` 15 399/275
   (`migrate convert` в CLI), `gearport-migrate` 6 673/88 (`lgs_plan`),
   `gearport-legacy` 2 939/72 (`G710Session` + откат по снимку),
   `gearport-qa` 1 906/41 (`fixture_manifests`).
3. **Новый раздел 1.3** - что нового после v4: волна 13 (session,
   slots, `migrate convert`, находки `wave13-review`) и волна 14
   (`lgs_plan.rs` 1228 строк + `quick-xml 0.1.01`, `fixture_manifests.rs`
   3 теста, `DeviceSnapshot`/`StepVerdict::Failed`/`G710Snapshot`,
   поправки спеков G710 E1-E7, `vendor-autoinstall-block.md` (WP14),
   8 новых отчётов).
4. **Раздел 5/5.1** - WP-статусы: WP1 закрыт (`gearport-qa` 40/40),
   WP5 - сессия с откатом (живой канал по-прежнему `[hypothesis]`),
   WP7 - `convert` в CLI + Rust `plan_lgs()`, добавлена строка WP14
   (спека, не реализовано).
5. **Раздел 7** - хвосты волн 13/14 с хешами коммитов и мержей
   (`wave13/w2..w8`, `wave14/w2, w4..w10`), волна 15 - этот документ.
6. **Раздел 8** - свежие прогоны (ниже), сводка пересчитана.

## Чем проверено

Только `D:\work\gearport\cargo-msvc.cmd`, из `D:\work\gearport-wt\w8`,
28.12.2026:

- `test -p gearport-qa --no-fail-fast` - 35 (либ) + 3
  (`fixture_manifests`) + 2 (`g710_replay`) + 0 (doc) = 40/40.
- `test -p gearport-legacy --no-fail-fast` - 68 (либ) + 3 (`replay`) =
  71/71 (72 атрибута: 1 не исполняется - `#[ignore]`/`cfg`).
- `test -p gearport-migrate --no-fail-fast` - 88/88.
- `test -p gearport-cli --no-fail-fast` - 273/273.
- `python -m unittest discover -s tools/tests` - 100/100.
- Статика: `find crates xtask -name '*.rs' | xargs cat | wc -l` =
  406 910; тест-атрибуты по крейтам - `grep -rE
  '#\[(test|tokio::test|gpui::test)'`.
- `gearport-device` 884/884 и `gearport-core` 529/529 - по прогону
  волны 13 (`72h-B-w8d`, `wave13-review`); код крейтов в волнах
  13-14 не менялся, повторный прогон не делал.
- Чтения сверены с деревом: `lgs_plan.rs` - `plan_lgs()`/`plan_lgs`
  экспортируется из `lib.rs`, `quick-xml = "0.1.01"` в
  `crates/gearport-migrate/Cargo.toml`; `session.rs` -
  `G710Snapshot`, `snapshot()`, `restore()`; `writer.rs` -
  `DeviceSnapshot`; `slots.rs` - `list_receiver_slots`.

## Откат

`git revert` коммита `wave15: code-map-v5` - затрагивает только
`docs/GEARPORT-CODE-MAP.md` и этот отчёт.

## Коммит

`wave15: code-map-v5` - `git add -A` в зоне волны:
`docs/GEARPORT-CODE-MAP.md`, `docs/reports/72h-B-w8e.md`.