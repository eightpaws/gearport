# Отчёт WP4 (72h-C-w3e): `default_dpi_index` в `binding::gaming`

Дата: 28.12.2026. Ветка: `wave12/w3`, worktree `D:\work\gearport-wt\w3`.
План: `docs/specs/g502x-gshift-dpi.md` (п. 2.2, 3.1).

Зона: `crates/openlogi-core/src/binding/gaming.rs` — единственный изменённый
код; плюс этот отчёт.

## Что сделано

Спека WP4 фиксирует два разрыва внутри зоны `binding::gaming`:

- 2.1 — G-Shift-слой не описан на уровне модели; план 3.1.2 прямо
  запрещает вводить `GShift` в стоковые слоты (слой остаётся пользовательской
  привязкой), а существующий тест
  `g502x_sniper_holds_the_dpi_and_gshift_stays_out_of_the_stock_table` уже
  фиксирует это — менять здесь нечего.
- 2.2 — «дефолтная ступень 1600» жила только в док-комментарии `G502_X`;
  `rebuild_dpi_cycles` стартовал с `presets[0]`.

Реализовано (зона 3.1.1):

1. `GamingLayout` получил поле `default_dpi_index: usize` — единственный
   владелец «дефолтной ступени» (`gaming.rs:67-73`).
2. Значения во всех четырёх раскладках:
   - `G502_X_LIGHTSPEED` — `2` (1600, прочитано из ROM-профиля 1);
   - `G502_LIGHTSPEED`, `G903_LIGHTSPEED` — `0` (дефолт не замерен,
     сохраняется текущее поведение агента);
   - `STANDARD_BUTTONS` — `0`, но лестница пуста, поэтому
     `default_dpi()` = `None`.
3. Метод `GamingLayout::default_dpi() -> Option<u16>` — читает ступень
   через индекс вместо ручной индексации у потребителей.

## Что НЕ сделано (вне зоны задачи)

- `orchestrator::rebuild_dpi_cycles` (`openlogi-agent-core`) всё ещё
  стартует с `nearest.unwrap_or(0)`; перевод на `default_dpi()` —
  отдельная задача по п. 3.1.1/3.5.10 спеки (зона `openlogi-agent-core`).
- UI (`gshift_layer_bar`, Prесеты лестницы в панели мыши, `DpiToggle`
  по `0x2202`) — п. 3.3, зона `openlogi-desktop`.
- Фикстура `g502-x-lightspeed-001` (кейсы `dpi-write`,
  `mouse-buttons-spy`) — п. 3.5.11, зона `fixtures`/`openlogi-fixture`.

## Проверка

- `cargo test -p openlogi-core` — 529 passed, 0 failed
  (включая 24 теста `binding::gaming`).
- Новые тесты:
  - `every_dumped_layout_boots_on_a_rung_of_its_own_ladder` —
    у каждой дампленной раскладки `default_dpi()` в границах её лестницы,
    у `STANDARD_BUTTONS` — `None`;
  - `g502x_boots_on_its_third_dpi_level` — `default_dpi_index == 2`,
    `default_dpi() == Some(1600)`.
- `cargo clippy -p openlogi-core --all-targets -- -D warnings` — чисто.
- `cargo check -p openlogi-agent-core` — потребители `GamingLayout`
  компилируются (поле аддитивное, литералы раскладок существуют только
  внутри `gaming.rs` — проверено поиском).

## Итог

`GamingLayout` теперь является единственным владельцем дефолтной ступени
DPI (п. 3.1.1): `G502_X_LIGHTSPEED` = 2 (1600). G-Shift остаётся
пользовательской привязкой (п. 3.1.2), стоковая таблица не менялась.