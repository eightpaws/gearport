# 72h-D · WP7: `lgs_plan` - реальный план с дублями целей (волна 21, w2)

Дата: 28.12.2026 · Ветка: `wave21/w2` (worktree `D:\work\gearport-wt\w2`)
Бага: `docs/reports/wave19-review.md` HIGH-3 (фактически обнаружен в
`docs/reports/72h-D-w4j.md`, волна 17: дубли целевых путей признаны
«одинаковыми в Rust и Python-эталоне», но отклонение `apply` - открытый баг).

## Причина

`plan_lgs` строил пункты плана с НЕуникальными `target.path`:

1. `build_settings_items` (`settings.json`): все `gameApplets[*]`
   получали одну цель `profile.json#game-applets`. Реальный LGS-план
   (6 арлет-привязок: Assetto Corsa, Audio Visualizer, CS:GO, Discord,
   Dota 2, Screen Sampler) давал 6 пунктов с одной целью.
2. `build_profile_items` (`profiles\*.xml`): для каждой `<mode>`
   одного `<pointer>` цели `dpi/{model}/reportrate` и
   `dpi/{model}/levels` не отличались по `shiftstate`. Реальный G600
   (3 режима) давал по 3 одинаковые цели.

`sandbox::apply` отклоняет две цели на один файл
(`SandboxError::DuplicateTarget`, код 2) - правомерно: бэкап и
идемпотентность работают на уровне файла, две записи в один файл
неразрелимы. Поэтому реальный LGS-план отклонялся, и e2e волны 19
(`81b1e741`, `scripts/e2e-migrate.cmd`) молча падал на демо-план §3:
доказана была миграция синтетики, а не реального LGS.

## Исправление (`crates/gearport-migrate/src/lgs_plan.rs`)

- `gameApplets`: цель `profile.json#game-applets/<tag>`, где `<tag>` -
  `sha_prefix8` ключа арлеты; тот же детерминированный тег уже
  использовался в `id` (`lgs-gameapplet-<tag>`) - цель и id теперь
  согласованы и гарантированно уникальны.
- `pointers/modes`: цель `dpi/{model}/<shiftstate>/reportrate` и
  `dpi/{model}/<shiftstate>/levels` (`<shiftstate>` - из атрибута
  `mode`; при пустом атрибуте - порядковый `modeN`), так что три
  режима одной мыши не делят одну цель.
- Страховка класса: `build()` записывает ошибку «дублирующиеся цели в
  плане» в `diagnostics.errors`, если дубли всё же появились. Раньше
  дубли находился только на стороне песочницы (после построения);
  теперь он виден до применения - класс высокая надёжность.

`id` и `source_ref.path` не менялись (только `target.path`), так что
потребители (`openlogi-cli::cmd::migrate`) не затронуты.

## Тест

`lgs_plan::tests::real_lgs_shape_has_unique_targets_and_applies` -
форма реального профиля из `docs/reports/e2e-migrate.log` (волна 19):
6 `gameApplets` с реальными ключами (`C:|Program Files|...`) +
`<pointer>` с тремя `<mode shiftstate=1..3>`, у каждого `reportrate`
и `dpitable`. Проверяется:

- дубли `target.path` и `id` отсутствуют (уникальность по построению);
- план проходит `sandbox::validate_plan` (контракт §3);
- `sandbox::apply_sandbox` реально применяет план (все пункты
  записаны/пропущены, `failed` пуст) - то есть исходный дефект
  «отклонён apply (код 2)» закрыт на уровне применения, а не только
  валидации.

## Чем проверено

- `cargo-msvc.cmd test -p gearport-migrate` - 103/103 OK (102 было,
  +1 новый тест); `cargo-msvc.cmd test -p openlogi-cli migrate` -
  OK (потребитель `plan_lgs` не сломан).
- `cargo-msvc.cmd clippy -p gearport-migrate --all-targets -- -D
  warnings` - 19 ошибок, все предсуществующие (`convert.rs`, `plan.rs`,
  `sqlite_ro.rs`; база волны 17); новых от правок - 0. Замечание
  волны 17 про `lgs_plan.rs` 101/100 строк закрылся сам: тест
  вынесен из-под ограничения (данные - в константах модуля).
- `cargo-msvc.cmd fmt -p gearport-migrate -- --check` - 65 блоков,
  все предсуществующие (волна 18/19: 87 на весь workspace, в том
  числе 65 в `gearport-migrate`); новый код в fmt-чистоте, существующий
  fmt-долг не тронут (решение вне зоны этой задачи).
- Живой прогон на реальном LGS-каталоге не выполнялся (нет доступа
  к `%LOCALAPPDATA%\Logitech\Logitech Gaming Software` на этой машине
  в данной сессии); форма данных восстановлена из
  `docs/reports/e2e-migrate.log` (волна 19).

## Отчёт

`docs/reports/72h-D-w2d.md` (этот файл). Коммит:
`wave21: lgs-plan-fix` (ветка `wave21/w2`, без пуша).