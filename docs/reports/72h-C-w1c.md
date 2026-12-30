# Отчёт WP1 (72h-C-w1c): Rust-прототип дифференциального раннера

Дата: 28.12.2026. Ветка: `wave6/w1`, worktree `D:\work\gearport-wt\w1`.

## Что сделано

Реализован `crates/gearport-qa/src/differential.rs` — Rust-прототип
дифференциального раннера: сравнение двух наборов исходящих HID-записей
(каждый `exchange.request` — отчёт, уходящий в устройство) из фикстур с
отчётом расхождений. Порт контрактов `tools/differential_runner.py`
(волна 5, w6c) в рантайм крейта; модуль подключён в `lib.rs`
(`pub mod differential;`).

Состав:

- `OutgoingRecord` (case, index, request, key) и `Trace`
  (`device`, `records`, `issues`) — трасса одной фикстуры,
  `Trace::from_cassettes` строит записи из кассет;
- `trace_fixture(id)` (`feature = corpus`) — загрузка трассы корпуса
  через существующий `load_fixture`;
- `CaseDivergence` / `DiffReport` / `compare_case` — сравнение по
  ключам (`RequestMatch::request_key`), `LEFT-ONLY`/`RIGHT-ONLY`
  по избытку мультимножеств, `ORDER DIFFERS` при равных мультимножествах
  в разном порядке, `BYTE DIVERGENCE` с тегом `sw_id` для ключ-совпадающих
  пар с разными байтами (спека 5.3: байтовый A/B, не по `& 0xF0`);
- кросс-устройство помечается явно (`CROSS-DEVICE`, спека 5.2.4),
  `verdict: CONVERGED | DIVERGENCE` с итогами по записям.

Значения `key` и ширины кадров не дублируются: Rust-прототип вызывает
владельцев решения `gearport-fixture` (`request_key`, `validate_report`),
в отличие от Python-зеркала.

## Чем проверено

Всё через `D:\work\gearport\cargo-msvc.cmd` (MSVC, `stable-x86_64-pc-windows-msvc`):

1. `test -p gearport-qa` — 26/26 PASS, 0 failed, включая 9 новых тестов дифрана:
   - `identical_traces_converge` — самотравнение сходится, `CONVERGED`;
   - `extra_record_is_reported_on_its_side` — избыток ловится на своей стороне;
   - `order_difference_is_detected` — перестановка ключей при равных
     мультимножествах помечается;
   - `sw_id_nibble_divergence_is_flagged` — `10010010000000` против
     `10010011000000`: ключ совпадает, байт 3 отличается нибблом —
     ловится и помечается `sw_id`;
   - `different_devices_are_flagged_cross_device` — пометка `CROSS-DEVICE`;
   - `hidpp20_key_masking_is_not_byte_invariant` — `10ff83b5030000`
     маскируется в `10ff83b0030000`, т.е. ключ не инвариантен к байтам
     (ловушка 5.2.2);
   - `corpus_traces_validate_clean` — g502-x-lightspeed-001: 63 записи,
     g512-001: 46 записей, `issues` пусты;
   - `corpus_cross_device_diff_diverges_byte_level` — 63 против 46,
     `DIVERGENCE`, `CROSS-DEVICE`;
   - `self_comparison_of_a_fixture_converges` — g502 против себя:
     `CONVERGED`;
2. `clippy -p gearport-qa --all-targets -- -D warnings` — 0 ошибок
   (после трёх итераций: `push_str(&format!)` → `writeln!`,
   `if !=` → `if ==`, `map().unwrap_or_default()` → `cloned()`);
3. `fmt -p gearport-qa` — применён; `differential.rs` отформатирован,
   в `lib.rs` rustfmt заодно выровнял существующий код (движок
   форматтера, не моё изменение стилем);
4. Живой корпус: `git status` — изменены `crates/gearport-qa/src/lib.rs`,
   новый `crates/gearport-qa/src/differential.rs`; ничего вне зоны
   `crates/gearport-qa/**` не тронуто (отчёт — документ, не код).

## Открытые точки (границы прототипа)

- A/B идёт на уровне байт и ключей фикстур, без живого
  `ReplaySession`/`ReplayChannelHandle::written_reports()` из двух
  реализаций (спека 5.3.1) — как и в Python-прототипе;
- проекция для кросс-устройства (байт фичи + аргументы, выровненные
  к 20-байтной форме) не реализована: Rust-версия всегда печатает
  `CROSS-DEVICE`-предупреждение и байтовый дифф;
- JSON-вывод не реализован; отчёт — текст, `DiffReport` отдаёт
  структурированные данные программно.