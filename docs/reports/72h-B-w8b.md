# Отчёт WP0.1: код-карта v3 (72h-B-w8b)

Дата: 28.12.2026. Ветка: `wave9/w8`, worktree `D:\work\gearport-wt\w8`.
Код не менялся; изменены `docs/GEARPORT-CODE-MAP.md` (v2 -> v3) и этот
отчёт.

## Что сделано

`docs/GEARPORT-CODE-MAP.md` переписан по фактическому состоянию дерева
после волн 1-8 (хвост `69b52821`, `wave9/w8`):

1. **Крейты** (таблица, раздел 1): все 24 крейта + xtask с фактическими
   LOC и тест-атрибутами; строки `gearport-migrate` (5 086 / 73),
   `gearport-legacy` (1 597 / 46, добавлен `encode.rs` - энкодеры G710+,
   волна 8), `gearport-qa` (1 457 / 35, `differential.rs` + `fuzz.rs`)
   получены из `find`/`grep` по дереву и сверены прогоном.
2. **Прогон тестов** (`cargo-msvc.cmd`, только эта обёртка, 28.12.2026):
   `openlogi-core` 527/527, `openlogi-cli` 241/241, `gearport-migrate`
   73/73, `gearport-legacy` 43+3/46, `gearport-qa` 35/35, `openlogi-flow`
   86 (61+19+6). Сноска * в таблице объясняет разницу атрибутов и
   прогонов.
3. **Раздел 1.1**: новые крейты/утилиты после v2 - `gearport-migrate`
   (волна 5, WP7), `openlogi migrate detect/plan` (CLI, волна 6/8),
   `gearport-legacy/src/encode.rs` (волна 8), `gearport-qa` `fuzz.rs`
   (волна 8), расширение `tools/` (6 Python-модулей + 3 тест-файла:
   `migrate_plan.py` 706/17, `sandbox_apply.py` 630/22,
   `differential_runner.py` 859 + `tools/tests/`), фикстуры (21 каталог
   `fixtures/devices/` + `fixtures/raw-hid/g710-001`).
4. **WP-статусы** (раздел 5.1): WP0/WP0.1 (частично: `brand.rs`/`paths.rs`,
   72h-B-w2/w2b), WP1 (есть: QA + дифраннер + фазз), WP2 (есть: 241),
   WP4 (есть: 11 слотов, PR не влит), WP5 (частично: `[hypothesis]`
   ждут USBPcap), WP6 (нет данных в дереве), WP7 (есть частично:
   `gearport-migrate` 73 + `openlogi migrate` 241 + песочница),
   WP8+ (нет; `vendor-modularity.md`).
5. **Зоны** (раздел 5) обновлены: импорт G HUB/LGS - есть (73 + 241),
   USB-путь G710+ - нет (ждёт USBPcap), `apply` вне песочницы - нет
   (намеренно), брендинг бинарей - нет.
6. **Статусы волн** (раздел 7) дополнены волнами 5-8 с коммитами и
   мерж-коммитами (`e8e5f787`, `74a461fb`, `d9094b76`, `69b52821`);
   волна 9 - текущая (карта v3 + этот отчёт).
7. Учтён `[AGENTS-map-amendment]`: тест-атрибуты считаются по
   `*.rs` с оговоркой о `#[cfg(test)]`/`#[tokio::test]`/`#[gpui::test]`.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p openlogi-core` - 527/527;
  `test -p openlogi-cli` - 241/241 (включая `cmd::migrate::tests`);
  `test -p gearport-migrate` - 73/73; `test -p gearport-legacy` -
  43+3/46 (реплей); `test -p gearport-qa` - 35/35; `test -p
  openlogi-flow` - 86 (61+19+6).
- LOC/тест-атрибуты: `find crates xtask -name '*.rs' -exec cat {} + | wc -l`
  (402 023) и `grep -rEc '#\[(tokio::|gpui::)?test\('`-счёт по крейтам
  (сумма 5 540); `#[gpui::test]` учтён обнаружением
  `grep -rEo '#\[[^]]*test[^]]*\]'` (desktop: 617 `#[test]` + 319
  `#[gpui::test]`).
- Фикстуры: `ls fixtures/devices` (21), `fixtures/raw-hid` (g710-001).
- Волны: `git log --oneline --merges` (хвост `69b52821`) +
  `docs/reports/` (волновых обзоров `wave1..wave7-review.md`).
- Секреты: не трогал, не логировал; `tools/` в зоне - только чтение.

## Коммит

`git add -A && git commit -m 'wave9: code-map-v3'`
(`docs/GEARPORT-CODE-MAP.md` + этот отчёт). ничего не пушено.
