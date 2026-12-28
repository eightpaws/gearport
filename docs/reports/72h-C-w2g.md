# WP20 (wave20/w2): `gearport-guard` — политика блокировки автоустановки софта как данные

Дата: 2026-12-28. Worktree: `D:\work\gearport-wt\w2`, ветка `wave20/w2`.
Зона: `crates/gearport-guard/**` + `Cargo.toml` (member) + этот отчёт.

## Что сделано

Новый крейт `crates/gearport-guard` — данные политики блокировки
вендорской автоустановки (`docs/specs/vendor-autoinstall-block.md`,
WP14 §3-§5) плюс чистый apply/rollback поверх абстрактного
бэкенда. Реальный реестр не читается и не пишется: ни один хостовый
бэкенд в крейте нет.

Структура:

- `src/policy.rs` — `PolicyValue` (путь, имя, DWORD) — политика как
  данные; `default_policy(deny_ids)` — три канала §3-§5
  (`ExcludeWUDriversInQualityUpdate`, `PreventDeviceMetadataFromNetwork`,
  `DenyDeviceIDsRetroactive` + опциональный `DenyDeviceIDs`);
  `blocked_ids()` — жёсткая граница §5 п.1: HWID `LOGITECH_VENDOR_ID`
  (`0x046d`, единый источник `openlogi-device-registry`, §8; дублей в
  крейте нет) в `DenyDeviceIDs` отклоняются на входе — проверка
  регистронезависимая, `USB\VID_046D&PID_…`/`usb\vid_046d&…` — ошибка.
- `src/backend.rs` — `RegistryBackend` (trait: `get`/`set`/`remove`) и
  `MemoryBackend` (`BTreeMap`, тестовый). Реестр здесь — канал
  доставки решения, не источник истины: истина в `policy`.
- `src/journal.rs` — `JournalEntry`/`RollbackJournal` (§9): старое
  значение на канал, `None` = «отсутствовало». JSON-сериализуем
  (`serde`), чтобы вызывающая сторона хранила журнал на диске.
- `src/apply.rs` — `apply_policy()`: для каждого значения сначала
  `get` в бэкенд (старое значение в журнал), потом `set`; ошибка
  бэкенда прерывает применение, журнал остаётся честным частичным.
  `rollback_journal()`: EXACT-возврат в обратном порядке (§9 п.3),
  значения, которых не было, удаляются. Без чтения бэкенда применение
  невозможно, без журнала откат невозможен — обе операции только
  через `RegistryBackend`.
- `#[cfg(test)] mod tests` внутри модулей (линта
  `tests_outside_test_module` схема соблюдена).

В корневой `Cargo.toml` крейт добавлен в `members` (зона — только
эта строка; `default-members` не тронуты).

Продуктовый код вне зоны не менялся; `openlogi-*` не переименованы.

## Проверка

Только через `D:\work\gearport\cargo-msvc.cmd` (MSVC, stable):

- `cargo-msvc.cmd test -p gearport-guard` — 10/10 passed (4 в
  `apply::tests`, 6 в `policy::tests`), 0 failed;
- `cargo-msvc.cmd clippy -p gearport-guard --all-targets -- -D
  warnings` — 0 ошибок; единственное предупреждение
  предсуществующее, `workspace.package.description` (корневой
  `Cargo.toml`, вне зоны);
- Коммит ворктри проверен: `git status` чист по зоне, ветка
  не менялась/не пушилась/не мержилась.

## Тестовое покрытие

- `logitech_hwids_are_rejected` / `rejection_is_case_insensitive` —
  §5 п.1: Logitech HWID в `DenyDeviceIDs` отклоняется;
- `foreign_hwids_are_allowed` — чужие HWID проходят;
- `empty_list_is_ok` — политика без `DenyDeviceIDs`валидна;
- `default_policy_covers_three_channels` — §3-§5 покрыты, все
  целевые значения `1`, без непустого deny-списка `DenyDeviceIDs`
  не появляется;
- `default_policy_rejects_logitech_hwid` — ошибка на уровне политики;
- `apply_then_rollback_restores_exact_snapshot` — журнал фиксирует
  старое (`Some(0)`) и отсутствующее (`None`), после `rollback`
  EXACT-возврат и удаление;
- `double_apply_both_journals_rollback_clean` — откат чистого
  повторного прохода;
- `backend_failure_stops_apply_with_partial_journal` — ошибка
  бэкенда прерывает применение (журнал — только до сбоя);
- `empty_journal_rollback_is_noop`.

## Итог

WP20 выполнены полностью в заданной зоне: крейт `gearport-guard`
создан, политика — данные, три канала §3-§5, `DenyDeviceIDs`
проверяется на `LOGITECH_VENDOR_ID` до записи, apply/rollback строго
через `RegistryBackend`, реальные ключи реестра не пишутся,
10/10 тестов зелёные, clippy чист.