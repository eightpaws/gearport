# Wave 56 - initial full gate report

Дата: 2026-12-30. Ветка: `wave56/gate-initial` (w16), база: `develop` = `7d2af359`
(fast-forward `8e0da322` -> `7d2af359`, без merge-коммита и без push).
Коммитер: `Anton <anton@korovin.info>`.

Инструмент: `cargo-msvc.cmd` (VS BuildTools 2022, `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`,
cargo 1.101.0, rust 1.101.0). Запуск из git-bash требует
`MSYS_NO_PATHCONV=1 cmd /c "call D:\work\gearport-wt\w16\cargo-msvc.cmd ..."`,
иначе аргументы теряются. Каталог `target` был пуст на старте.

## 1. Тесты всего workspace

### Прогон 1 (fail-fast, как задано в задаче)

Команда:

    ./cargo-msvc.cmd test --workspace

Время: 12:42:26 - 13:07:50 (approx. 25.4 min) - больше 20 мин, поэтому по правилам
задачи прогон остановлен и зафиксирован, ниже - целевые прогоны.

Итог: EXIT 101. Остановился на цели `-p gearport-overlay --bin gearport-overlay`
(72 passed, 4 failed). К этому моменту выполнено 45 целей, суммарно 5585 passed,
4 failed, 5 ignored. Оставшиеся после overlay цели в этом прогоне не выполнялись.

### Прогон 2 (полный охват, --no-fail-fast)

Команда:

    ./cargo-msvc.cmd test --workspace --no-fail-fast

Время: 13:15:16 - 13:16:51 (approx. 1.6 min, инкрементальный кэш прогона 1).

Итог: EXIT 101. 70 целей запущено, 67 ok, 3 FAILED. Суммарно:
5793 passed, 8 failed, 7 ignored.

### Упавшие тесты (8)

1. `gearport-cli --lib` (480 passed, 1 failed):
   `cmd::guard::tests::apply_confirmed_then_rollback_restores_exact_snapshot`
   - падение: `guard.rs:1464: "повтор: не удалось сохранить журнал ни в один каталог"`.
   - В прогоне 1 (та же сборка) тест ПРОШЕЛ (481/0), одиночный перезапуск
     `cargo-msvc.cmd test -p gearport-cli --lib guard::tests::apply_confirmed` - ПРОШЕЛ.
   - Вывод: нестабильный (flaky) тест, не воспроизводится; сам файл `guard.rs`
     добавлен в wave32, т.е. это не регрессия wave56. Класс: среда/гонка,
     требует отдельного разбора владельцем guard-кода (w10/w12).

2-5. `gearport-overlay --bin` (72 passed, 4 failed):
   - `ring::tests::reusable_ring_window_resets_hover_hands_off_session_and_retitles`
   - `tests::all_four_overlay_windows_are_named_in_the_active_language`
   - `tests::multi_display_ring_opening_names_every_window`
   - `tests::overlay_window_titles_keep_brand_and_translate_in_every_locale`
   - Причина: реbrand wave56 (`ae3c24d4 chore: rebrand links and start 0.1.0 alpha`,
     `4e96e0c0 fix: install binaries as Gearport.exe ...`, оба 2026-12-30) поменял
     бренд-строки на "Gearport ...", а тесты в `crates/gearport-overlay/src/tests.rs`
     (последнее изменение `fe60c43f`, 27.12) по-прежнему ждут "Gearport ...":
     `left: Some("Gearport Actions Ring"), right: Some("Gearport Actions Ring")`;
     для be-локали: `"be overlay.actions_ring_window_title dropped brand name:
     Gearport Кола дзеянняў"` (тест требует вхождение "Gearport").
   - Вывод: УПАДКИ ИЗ-ЗА ИЗМЕНЕНИЙ WAVE56 - тесты устарели относительно реbrand-а,
     требуют обновления вместе с брендом ( владельцы: overlay/GUI, w15/w13).

6-8. `xtask --bin` (200 passed, 3 failed):
   - `commands::macos::bundle::identity::tests::a_dev_bundle_fails_production_verification`
     - ожидает в ошибке `"org.gearport.gearport-dev"`, реально
       `CFBundleIdentifier is Some("org.gearport.gearport-dev")` - устаревшее
       ожидание после реbrand-а wave56 (identity переименован), тест не обновлён.
   - `commands::release::checkout_version_bump::tests::manifest_history_finds_a_nonstandard_version_bump`
   - `commands::release::checkout_version_bump::tests::release_commit_subject_wins_over_manifest_history`
     - оба падают на `git commit --quiet --message "..."` с кодом 1 в временном
       репозитории. Причина - глобальная конфигурация машины:
       `core.hooksPath=D:/Programs/hermes/scripts/git-hooks` (pre-commit хук
       запрещает коммиты не-docs/chore/release в master), а тестовый репозиторий
       стартует на ветке master. Воспроизводится при одиночном перезапуске.
     - Вывод: БЕЙЗЛАЙН-СРЕДОВАЯ ОШИБКА (хук на машине), не регрессия кода;
       чинится обходом хука в тесте (`-c core.hooksPath=`) или настройкой тестов.

### Итог по тестам

Бейзлайновых (до-wave56) падений кода НЕ найдено. Все 8 падений делятся на:
4 - устаревшие ожидания реbrand-а wave56 (overlay + xtask identity),
2 - средовая ошибка git-хука (xtask), 1 - flaky (cli guard).

## 2. Clippy

Команда (как задано):

    ./cargo-msvc.cmd clippy -p gearport-cli -p gearport-guard -p gearport-agent-core -p gearport-ipc --all-targets -- -D warnings

Итог: EXIT 101. Единственная показанная ошибка (fail-fast оборвал остальные):

- `gearport-guard` (lib test): `error: useless conversion to the same type:
  std::string::String`, `crates/gearport-guard/src/vendor_process.rs:816`
  (`service_registry_path("LGHUBUpdaterService").into()`).
  Строка добавлена в `0158a96e` (2026-12-30, w4) - ОШИБКА WAVE56.

Дополнительные прогоны (для полноты картины, т.к. fail-fast скрыл остальные):

    ./cargo-msvc.cmd clippy -p gearport-cli -p gearport-ipc --all-targets -- -D warnings
    -> ПРОШЕЛ (rc=0, 26.2 s)

    ./cargo-msvc.cmd clippy -p gearport-cli -p gearport-agent-core -p gearport-ipc --all-targets -- -D warnings
    -> EXIT 101, 3 ошибки, все в `gearport-agent-core`:
    - `src/guard.rs:23` `needless_pass_by_value` (`execute(request: GuardRequest)`),
      строка из `f717a3af` (2026-12-30) - ОШИБКА WAVE56;
    - `src/migrate.rs:270` `uninlined_format_args` (`format!("{}.tmp", stamp)`);
    - `src/migrate.rs:419` `uninlined_format_args` (`"{} not committed", entry`);
      обе из `65668600` (2026-12-30) - ОШИБКИ WAVE56.

Итого clippy: зелёные `gearport-cli`, `gearport-ipc`; красные `gearport-guard` (1)
и `gearport-agent-core` (3), все 4 ошибки - из коммитов wave56 сегодня.

## 3. Предупреждения сборки (не блокирующие)

Из прогона 2 (14 строк warning):

- `crates/gearport-desktop/src/windows/settings.rs:673` - unused import
  `gpui_kit::component::WindowExt as _`;
- `crates/gearport-desktop/src/features/g710/panel.rs:148` - associated function
  `status_button` is never used;
- `crates/gearport-desktop/src/state/g710.rs:105` - variant `AgentUnreachable`
  is never constructed;
- `crates/gearport-desktop/Cargo.toml:97` - unused dependency `gearport-device`;
- `crates/gearport-ui/Cargo.toml:14` - unused dependency `gearport-core`;
- 6x `LF will be replaced by CRLF` (git-шум в тестах, создающих репозитории).

## 4. Что НЕ трогали

Только отчёт; код, локали и чужие файлы не менялись. Push не делался.

Краткий список действий для владельцев (вне этой задачи):

1. Обновить тесты брендов в `gearport-overlay` и `xtask/.../identity/tests.rs`
   под "Gearport" (владельцы w15/w13 с учётом N2/N3).
2. Починить 4 clippy-ошибки wave56 (`vendor_process.rs:816`, `guard.rs:23`,
   `migrate.rs:270,419`) - владельцы w10/w4.
3. Разобрать flaky `apply_confirmed_then_rollback_restores_exact_snapshot`
   (журнал не сохраняется - ошибка на русском из рантайма).
4. Обойти глобальный `core.hooksPath` в xtask-тестах (`-c core.hooksPath=`).