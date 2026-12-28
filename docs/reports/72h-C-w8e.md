# Отчёт WP4 (72h-C-w8e): спека G502 X G-Shift / многоступенчатый DPI

Дата: 28.12.2026. Ветка: `wave11/w8`, worktree `D:\work\gearport-wt\w8`.
Код не менялся, сборка/тесты не требовались (задача - документация):
`cargo-msvc.cmd` не вызывался, коммит - `wave11: gshift-dpi-spec`.

## Что сделано

`docs/specs/g502x-gshift-dpi.md` (новый) - спека «чего не хватает для
G-Shift и многоступенчатого DPI» в `binding::gaming` и фичах мыши,
план реализации и тесты на фикстуре. Структура:

1. «Что уже есть» (верифицировано по коду, со ссылками `файл:строка`):
   - `binding::gaming`: `G502_X_LIGHTSPEED` (11 слотов, `G6 =
     DpiShift`, `G7/G8 = Previous/NextDpiPreset`, `G9 = None`;
     `stock_dpi_presets = [800, 1200, 1600, 2400, 3200]`,
     `model_keys ["0409f", "1409f"]`) + `G502_LIGHTSPEED`,
     `G903_LIGHTSPEED`.
   - G-Shift: `Action::GShift` (`action.rs:333`), `is_held`
     (`action.rs:562-565`), `Binding::Single(GShift).is_gshift()`
     (`value.rs:204`), `gshift_bindings`/`uses_gshift`
     (`per_device.rs:519-554`), `shift_bindings_for`
     (`capture_plan.rs:293`), `InputDispatcher::start_gshift/
     end_gshift` (`dispatch.rs:149-172`), `HookMaps::shift_held`/
     `shift_binding` (`runtime/hook.rs:59-97`), хост-режим под
     G-Shift (тесты `capture_plan.rs`), `BindingLayer::GShift` в
     desktop (`state/bindings.rs:185`, `app/detail.rs:310-356`).
   - Многоступенчатый DPI: `DpiCycleState` (`dpi.rs:112-235`:
     `presets`, `cycle`, `step_up/step_down[_from]`, `lowest`),
     `HeldDpiShifts` (`runtime.rs:616-681`), `dpi_presets` в
     конфиге (`config/device.rs:270-273`), `set_dpi`/`read_dpi`
     (`ipc.rs:1013, 1022`), `DpiPanel`/`PresetChip`
     (`features/pointer/dpi.rs`).
2. «Чего не хватает» (гэпы):
   - 2.1 `GamingLayout` не описывает G-Shift-слой модели (ни
     владельца слоя, ни дефолтов слоя); `GShift` никогда не стоковая
     функция - зафиксировано тестом C-w8 #4 (`gaming.rs:579-600`);
   - 2.2 «дефолтная ступень 1600» = только док-комментарий
     (`gaming.rs:127-128`); `rebuild_dpi_cycles` стартует с
     `presets[0]` (`orchestrator.rs:1494`, `nearest.unwrap_or(0)`);
   - 2.3 UI: `gshift_layer_bar` только при `current_gaming_layout()
     .is_some()` (`detail.rs:313`); `DpiToggle` - только при
     `dpi_gestures` (`inspector.rs:265`), а у G502 X `0x1b04` нет
     (`fixtures/README.md:261`);
   - 2.4 `DpiShift` = жёстко `lowest()`; «удержать N-й уровень» не
     выражено;
   - 2.5 кассета `g502-x-lightspeed-001` не содержит `set_dpi`,
     `0x8110`-сессии `set`/`clear`, слот-спай (README:265).
3. «План реализации»: `default_dpi_index` в `GamingLayout`;
   «целевой уровень удержания» в `DpiCycles`; `gshift_layer_bar` по
     `uses_gshift`; `PresetChip` в панель мыши; `DpiToggle` по
     `0x2202`; тесты на фикстуре: кейсы `dpi-write`
     (`0x2202 set_dpi` через `CassetteReplay`) и `mouse-buttons-spy`
     (`0x8110 get/set/clear`), `cargo test -p gearport-qa` +
     `trace_fixture`; регресс `capture_plan`.
4. «Критерии приёмки» + «Ссылки» (`g502x-live-checklist.md`,
   `72h-C-w8.md`, `fixtures/README.md`, `ipc/AGENTS.md`).

## Чем проверено

- Чтение кода (источники правды): `binding/gaming.rs`,
  `binding/action.rs:220-267, 560-566`, `binding/value.rs:204-206`,
  `config/device.rs:170-283`, `config/per_device.rs:115-129,
  519-576`, `capture_plan.rs:54-95, 293-301, 640-720`,
  `agent-core/src/dpi.rs` (весь), `runtime.rs:616-719`, `runtime/hook.rs:35-97`,
  `orchestrator.rs:1454-1506`, `desktop/features/mouse/view.rs:60-160`,
  `inspector.rs:260-291`, `desktop/app/detail.rs:300-356`,
  `features/pointer/dpi.rs`, `ipc.rs:1013-1022`,
  `fixtures/README.md:259-290`, `fixtures/devices/g502-x-lightspeed-
  001/{manifest.json,cases/}`.
- `D:\work\gearport\cargo-msvc.cmd` не запускался - задача только
  документация (код не менялся), прогон тестов не требуется.
- Вся фактическая база - из чтения исходников и фикстур в этом
  дереве (перечислены выше), ничего по памяти или из старых
  отчётов.

## Коммит

`wave11: gshift-dpi-spec` - `docs/specs/g502x-gshift-dpi.md`
(новый) + этот отчёт. Никаких сторонних файлов в ворктри нет
(проверено `git status`).