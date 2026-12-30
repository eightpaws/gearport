# 72h-C-w8d: WP7 - маппинг LGS / G HUB на кнопки и действия Gearport

Дата: 2026-12-28. Ветка: `wave8/w8`, worktree `D:\work\gearport-wt\w8`.
Код не менялся: только `docs/specs/legacy-import-map.md` (новый) и этот
отчёт. Сборка/тесты не требовались - документация.

## Что сделано

`docs/specs/legacy-import-map.md` - семантический слой над
`docs/specs/migrate-contract.md` (контракт `gearport migrate`) и
спеками источников (`lgs-settings.md`, `lgs-settings-sample.md`,
`ghub-settings-schema.md`):

- целевая модель Gearport: сущности `config.toml` (`bindings`,
  `gshift_bindings`, `per_app_bindings`, `[apps]`, `dpi`, `dpi_presets`,
  `smartshift`, `report_rate`, `pointer_speed`, `lighting`,
  `onboard_memory`, `g_key_owner`) + каталоги `Action` (~60 вариантов) и
  `ButtonId`;
- LGS 9.04: таблица «структура -> цель» (профиль файл, `contextid`,
  `shiftstate`, `macroguid`, `reportrate`, `dpitable`, `movement`,
  `backlight`, `settings.json`), таблица «тип макроса -> `Action`»
  (keystroke/natural/mousefunction/hotkeys/function/multikey),
  таблица `contextid -> ButtonId` (Button1..9, G6..G9, GPC G1..G5/M1-M3/
  MR, G710 - нет цели);
- G HUB: формат `slotId` + `parse_slot`, таблица `SLOT_BUTTON_MAP`
  (13 позиций: g6..g9 -> `ButtonId::G6..G9` verified; g1..g5/g10/g11 ->
  UNMAPPED; scroll1/2 -> кандидат; `*_mouse_settings` ->
  NOT-A-BINDING); что из БД читается и не мигрируется;
- сводный чек-лист «маппится / не маппится» по обеим технологиям;
- примеры: G502 X (G HUB, живой хост - 27 назначений, вывод плана
  приведён как есть) и G710 (LGS, живой хост - 65 макросов, категории
  назначений, вывод: рантайм-импорт невозможен, G-клавиши живут в
  onboard-памяти, продукт `hid_only`, `gearport-legacy` только
  декодирует);
- раздел воспроизведения: `tools/migrate_plan.py`, `tools/migrate_plan.py
  --lgs`, `gearport migrate detect`.

## Чем проверено

- `python tools/migrate_plan.py` (только чтение) - G502 X: 1
  устройство `g502x_lightspeed`, 1 профиль, 27 слотов; сверено с
  `slotId`; секретные значения в выводе маскируются.
- Read-only зонды `tmp/legacy_probe*.py` (вне git, `/tmp/` в
  `.gitignore`) по `%LOCALAPPDATA%\Logitech\Logitech Gaming Software\
  profiles\{09D92D75-...}.xml`: 65 макросов; категории назначений
  (Keyboard G1..G18 x shift 1/2/3 = 54; Function.Keyboard G1..G12 x
  1/4 = 24; LeftHandedController G1..G29 x 1/2/3 = 87; Mouse
  Button1..8; G300 Button1..9 x 1/2/3 = 27); `pointer` G600:
  `reportrate=500`, `dpitable` x5; `backlight` G300/G710; сверено с
  `lgs-settings-sample.md`.
- Таблица `SLOT_BUTTON_MAP` и `parse_slot` сверены с
  `crates/gearport-migrate/src/plan.rs`; формат `per_app_bindings` -
  с `docs/CONFIGURATION.md`.
- Финальная вычитка: 0 длинных тире (проверено `grep -cP "\x{2014}"`),
  0 табов, внутренние ссылки на разделы (2.2/2.3/2.4/5.1/5.2)
  исправлены.

## Откат

`git revert` коммита `wave8: legacy-import-map` (затрагивает только
`docs/specs/legacy-import-map.md` и `docs/reports/72h-C-w8d.md`).
