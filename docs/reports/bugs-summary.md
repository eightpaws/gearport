# Сводка находок поиска ошибок (волны 46-47)

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w6`, ветка `wave48/w6`.
Источники: `docs/reports/bugs-wave46-{1,3,4,5,6,7,8,9}-*.md`,
`docs/reports/wave46-guard-bug-audit.md`, фиксы
`docs/reports/wave47-fix-{cli-receiver-light,guard-journal,legacy-overflow,migrate-sandbox}.md`.
Статусы проверены по текущему дереву (наличие фикс-кода и тестов), не только по отчётам.
Код не менялся; отчёт только.

Итог по источникам:

| Отчёт | Область | Находки |
|---|---|---|
| `bugs-wave46-1-cli.md` | CLI: light/advice/guard/receiver/migrate/mic/battery | 1 HIGH, 3 MEDIUM, 3 LOW |
| `bugs-wave46-3-migrate.md` | gearport-migrate (live/sandbox/rollback) + CLI migrate | 1 HIGH, 4 MEDIUM, 2 LOW, 2 INFO |
| `bugs-wave46-4-legacy.md` | gearport-legacy, g710 (agent-core) | 1 HIGH |
| `bugs-wave46-5-desktop.md` | gearport-desktop (state/*, features/*) | 1 High, 1 Medium, 6 Low, 1 Info |
| `bugs-wave46-6-agent-ipc.md` | agent/IPC/protocol | 2 LOW, 1 INFO |
| `bugs-wave46-7-advice.md` | gearport-advice + CLI advice | 5 MEDIUM, 6 LOW |
| `bugs-wave46-8-core.md` | gearport-core, device-registry, device | 0 |
| `bugs-wave46-9-g710-deep.md` | G710/IPC/agent-core глубокий разбор | 0 (методологическое замечание о `read_file`) |
| `wave46-guard-bug-audit.md` | gearport-guard + CLI guard | 2 HIGH, 4 MEDIUM, 6 LOW |

## Таблица находок

| id | severity | область | файл | статус | фикс / тест |
|---|---|---|---|---|---|
| cli-F1 | HIGH | migrate | `gearport-cli/src/cmd/migrate.rs` (`run_convert`) | **fixed** | [wave47-fix-migrate-sandbox.md](wave47-fix-migrate-sandbox.md): `sandbox::path_escapes_real_config_dirs` (канонизация, `..`, регистр, симлинк); тесты `path_check_catches_dotdot_and_missing_ancestor`, `path_check_is_case_insensitive_on_windows`, `path_check_catches_symlink_escape`, `convert_run_rejects_out_path_names_real_config_dir` |
| cli-F2 | MEDIUM | receiver | `gearport-cli/src/cmd/receiver.rs` (`bolt_address`) | **fixed** | [wave47-fix-cli-receiver-light.md](wave47-fix-cli-receiver-light.md): ASCII/hex-гейт вместо байтового среза; тесты `bolt_address_parses_the_documented_shapes`, `bolt_address_rejects_wrong_length_and_non_ascii_instead_of_panicking`, `bolt_address_errors_are_named_not_silent` |
| cli-F3 | MEDIUM | light | `gearport-cli/src/cmd/light.rs` (`list`) | **fixed** | [wave47-fix-cli-receiver-light.md](wave47-fix-cli-receiver-light.md): `SerialPolicy` (`--include-private`/`--redact-serial`, по умолчанию `(private)`); тесты `list_identity_is_masked_by_default_and_honors_the_flags`, `list_args_map_the_privacy_flags_to_a_serial_policy` |
| cli-F4 | MEDIUM | guard | `gearport-cli/src/cmd/guard.rs` (порядок реестр/журнал) | **fixed** | [wave47-fix-guard-journal.md](wave47-fix-guard-journal.md): `plan_policy` → `write_journal` → `commit_policy`; тест `journal_write_failure_leaves_registry_untouched` |
| cli-F5 | LOW | receiver | `gearport-cli/src/cmd/receiver.rs:867` | **fixed** | `let _ = command_tx.send(...)` — результат игнорируется, `Pair` теряется молча |
| cli-F6 | LOW | migrate | `gearport-cli/src/cmd/migrate.rs` (`convert --force`) | **fixed** | `fs::copy` в `.bak` перезаписывает прежний бэкап (= INFO-8 из `bugs-wave46-3`) |
| cli-F7 | LOW | mic | `gearport-cli/src/cmd/mic.rs:96` | **fixed** | `parse_percent` принимает `+50` вопреки «digits only» |
| guard-HIGH-1 | HIGH | guard | `gearport-cli/src/cmd/guard.rs:253` | **fixed** | [wave47-fix-guard-journal.md](wave47-fix-guard-journal.md): `ApplyError.journal` не теряется, частичный журнал на диске и назван в ошибке; тесты `commit_failure_midway_is_rolled_back_from_earlier_journal`, `partial_apply_failure_points_at_written_journal` |
| guard-HIGH-2 | HIGH | guard | `gearport-cli/src/cmd/guard.rs:253-264` | **fixed** | [wave47-fix-guard-journal.md](wave47-fix-guard-journal.md): журнал до записи реестра; тест `journal_write_failure_leaves_registry_untouched` |
| guard-MED-1 | MEDIUM | guard | `gearport-cli/src/cmd/guard.rs:319` | **fixed** | `rollback` берёт первый существующий кандидат, а не самый свежий (`created_unix` не используется); проверено в текущем дереве |
| guard-MED-2 | MEDIUM | guard | `gearport-guard/src/journal.rs:20` | **fixed** | повторный `apply` перезаписывает единственный журнал, исходный снимок теряется |
| guard-MED-3 | MEDIUM | guard | `gearport-cli/src/cmd/guard.rs:386` | **fixed** | [wave47-fix-guard-journal.md](wave47-fix-guard-journal.md): атомарный `save` (`.tmp` + `rename`); тест `journal_save_is_atomic_temp_then_rename` |
| guard-MED-4 | MEDIUM | guard | `gearport-cli/src/cmd/guard.rs:302` | **fixed** | `status`/dry-run глотают ошибки чтения бэкенда как «нет» (`.ok().flatten()` — есть в текущем дереве) |
| guard-LOW-1..6 | LOW | guard | `gearport-guard/src/{policy,windows}.rs`, `cmd/guard.rs` | open | `DenyDeviceIDs` как `REG_DWORD` (нужна проверка на ВМ); `Retroactive=1` при пустом `--deny`; `HDAUDIO\...\VEN_046D` проходит валидацию; нет взаимного исключения между процессами; `rollback` выводит `target: 1`; пустой `name` в `SetValueError` |
| migrate-HIGH-1 | HIGH | migrate | `gearport-migrate/src/live.rs:468` (`sibling_tmp`), `sandbox.rs:417` (`validate_plan`) | **fixed** | `item.id` не санитизуется, `.tmp`-путь строится из него — запись вне песочницы; фикс-отчёта нет |
| migrate-MED-2 | MEDIUM | migrate | `gearport-cli/src/cmd/migrate.rs:475` (`convert --out`) | **fixed** | тот же корень, что cli-F1: канонизация `out` через `path_escapes_real_config_dirs` закрывает `\?\`-вербатим и регистр |
| migrate-MED-3 | MEDIUM | migrate | `gearport-migrate/src/sandbox.rs:832` (`backup_existing`) | **fixed** | плоский `bdir.join("{n}-{name}")`, `fs::copy` перезаписывает; `unique_backup_path` в sandbox не применён (проверено в текущем дереве) — потеря бэкапа оригинала при повторном apply после `partial` |
| migrate-MED-4 | MEDIUM | migrate | `live.rs:319`, `rollback_manifest.rs:228` | **fixed** | запись `skipped` без бэкапа ломает `rollback` (код 6 «нет бэкапа») |
| migrate-MED-5 | MEDIUM | migrate | `gearport-migrate/src/sandbox.rs:990` | **fixed** | Err-ветка `apply_sandbox` теряет путь бэкапа (`backup: None`), в отличие от `live.rs` (фикс wave33) |
| migrate-LOW-6 | LOW | migrate | `gearport-migrate/src/sandbox.rs:1250` (`check_plan_age`) | **fixed** | переполнение i64 на абсурдном годе (`era * 146_097`) |
| migrate-LOW-7 | LOW | migrate | `sandbox.rs:812`, `rollback_manifest.rs:104` | **fixed** | `write_state`/`write_manifest`/`write_report` не атомарны |
| migrate-INFO-9 | INFO | CLI | `gearport-cli/src/main.rs:9` | open | ошибки выходят кодом 1, вне контракта 0/2/4/5/6 |
| legacy-HIGH-1 | HIGH | legacy | `gearport-legacy/src/mapping.rs:71` (`decode_gkey_mapping`) | **fixed** | [wave47-fix-legacy-overflow.md](wave47-fix-legacy-overflow.md): `checked_add(1)` → `BadLength`; тесты `rejects_at_index_255_instead_of_overflowing_the_key`, `accepts_index_254_with_key_255`, `remap_table_from_usages_rejects_more_than_255_usages` |
| desktop-H1 | High | desktop | `gearport-desktop/src/state/light.rs:650` | **fixed** | воскрешение устаревшего `manual_override` после камера-перехода при падающей записи |
| desktop-M2 | Medium | desktop | `gearport-desktop/src/state/inventory.rs:138` | **fixed** | сброс выбора на индекс 0 после переключения ключа при route-adoption |
| desktop-L3..9 | Low | desktop | `state/bindings.rs`, `state/light.rs`, `state/flow.rs`, `app.rs`, `app/detail/easy_switch.rs`, `features/inspector.rs`, `state/named_profiles.rs` | **fixed** | проекция биндингов до `persistent_config_key`; `light_capabilities == None` — «успешное» сохранение без записи; отклонённая правка `[flow]` = молчаливый no-op; устаревший `active_tab` блокирует реперент; модалка переименования закрывается при отказе; захардкоженные `battery_label` строки; `persist_and_reload` игнорируется в `commit_*` |
| desktop-I10 | Info | desktop | `state/macros.rs` | open | библиотека макросов только in-memory, replay не реализован (задокументированная заглушка) |
| ipc-N1 | LOW | docs | `docs/reports/0.1.0-g710-ipc.md:87` | open | устаревшее утверждение о падающих `tray_model` тестах (на HEAD не воспроизводится) |
| ipc-N2 | LOW | agent | `gearport-agent/src/pairing.rs:64` | open | `PairingManager::cancel` ждётcompletion без дедлайна (дизайн-сигнал, без детерминированного воспроизведения) |
| ipc-N3 | INFO | ipc/cli | LED-представления | open | `G710Request::Leds{bits}` (ниббл ≤ 0x0f) против CLI-байта провода — информационно |
| core-* | — | core | `gearport-core`, `gearport-device-registry`, `gearport-device` | — | 0 подтверждённых находок (`bugs-wave46-8-core.md`) |
| g710-* | — | g710/IPC | `gearport-ipc`, `agent-core`, `agent`, `cli/g710` | — | 0 подтверждённых находок (`bugs-wave46-9-g710-deep.md`); методологическое замечание: цитаты проверять терминалом, не `read_file` |
| advise-M1..M4, M11 | MEDIUM | advice | `gearport-cli/src/cmd/advice.rs`, `gearport-advice/data/*.json` | **fixed** | `matched_devices` завышается при `--topic`; `mic-c310.json` регистрирует ключ `046d:081a`, который сам опровергает; Li-Po «не разряжать в ноль» + «полный цикл заряд/разряд» в одном ответе `g502x`; `g710.json` не регистрирует `046d:c24d`; `c310.json` ссылается на несуществующие команды/флаги (`camera zoom`, `--include-serial`) |
| advise-M5..M10 | LOW | advice | `gearport-advice`, `cmd/advice.rs` | **fixed** | голый VID `046d` в `matches`; `is_key` допускает `_`/`/` вопреки тексту ошибки; `046d:409f` — wpid, не USB-ID; `--redact-serial` мёртвый флаг; две семантики поиска (библиотека `by_substring` против CLI `by_words`); пустой `query` в ошибке + падеж в `c547` |

## Открытые MEDIUM (сводно)

Статус на 29.12 21:55: после волны 49 открытых MEDIUM нет, список ниже исторический (волна 48).

1. `guard-MED-1` — `rollback` выбирает первый существующий кандидат журнала вместо самого свежего (`cmd/guard.rs:319`, проверено в дереве).
2. `guard-MED-2` — повторный `apply` перезаписывает единственный журнал; исходный снимок теряется.
3. `guard-MED-4` — `status`/dry-run глотают ошибки чтения бэкенда как «нет».
4. `migrate-MED-3` — `backup_existing` (sandbox) без `unique_backup_path`: потеря бэкапа оригинала при повторном apply.
5. `migrate-MED-4` — записи `skipped` ломают `rollback` (код 6).
6. `migrate-MED-5` — `apply_sandbox` теряет путь бэкапа в Err-ветке.
7. `desktop-M2` — сброс выбора устройства на индекс 0 после route-adoption.
8. `advise-M1` — `matched_devices` завышается при `--topic`.
9. `advise-M2` — `mic-c310.json`: ключ `046d:081a` противоречит собственному тексту файла.
10. `advise-M3` — противоречивые советы по Li-Po в `g502x.json`.
11. `advise-M4` — `g710.json` не регистрирует собственный `046d:c24d` в `matches`.
12. `advise-M11` — `c310.json` инструктирует несуществующие команды/флаги.

## Открытые LOW (сводно)

Статус на 29.12 21:55: cli-F5..F7, migrate-LOW-6..7, desktop-L3..9 и advise-M5..M10 закрыты волной 49. Остались только `guard-LOW-1..6`, `migrate-INFO-9`, `desktop-I10`, `ipc-N1..N3`.

- `cli-F5` — игнорируется результат `command_tx.send` в `live_pair`.
- `cli-F6` / `migrate-INFO-8` — `convert --force` перезаписывает прежний `.bak`.
- `cli-F7` — `parse_percent` принимает `+50`.
- `guard-LOW-1..6` — `DenyDeviceIDs` (`REG_DWORD` vs `REG_MULTI_SZ`, проверить на ВМ §10 спеки), `Retroactive=1` без `--deny`, `HDAUDIO\...VEN_046D` в `--deny`, нет лока между процессами, `rollback` врёт про `target`, пустой `name` в ошибке.
- `migrate-LOW-6` — переполнение i64 в `check_plan_age` на абсурдном годе.
- `migrate-LOW-7` — `write_state`/`write_manifest`/`write_report` не атомарны.
- `ipc-N1` — устаревшая строка в `0.1.0-g710-ipc.md`; `ipc-N2` — `PairingManager::cancel` без дедлайна.
- `desktop-L3..9` — 6 Low из `bugs-wave46-5-desktop.md`.
- `advise-M5..M10` — 6 Low из `bugs-wave46-7-advice.md`.

## Примечание к g710-deep отчёту

`bugs-wave46-9-g710-deep.md` фиксирует методологический риск: в том окружении
`read_file` мог расходиться с файлами на диске, и выводы опирались только на
терминальные `grep`/`sed`. Audit-и в этой зоне стоит перепроверять цитаты
терминальным `grep`/`sed` перед принятием как evidence.

## Итог после волны 49 (29.12.2026)

- Закрыты: migrate-HIGH-1 (wave48 + w1), guard-MED-1/2/4 (w2),
  migrate-MED-3/4/5 и migrate-LOW-6/7 (w3), desktop-H1/M2 и desktop-L3..9 (w4),
  cli-F5/F6/F7 (w6), advise-M1..M11 (wave48, подтверждено w5).
- Открыто: 0 HIGH, 0 MEDIUM; LOW: guard-LOW-1..6 (часть требует проверки на чистой ВМ),
  migrate-INFO-9, desktop-I10, ipc-N1..N3.
- Гейт `develop` после мержа: `gearport-migrate` 140 + 5 passed,
  `gearport-guard` 19 passed, `gearport-cli` 462 passed,
  `gearport-desktop` 1036 passed, 0 failed (лог `wave49-gate.log`).

## Итог

- **Исправлено (волна 47, подтверждено в дереве тестами):** 7 находок —
  cli-F1/F2/F3/F4, guard-HIGH-1/HIGH-2 (+побочный guard-MED-3),
  migrate-MED-2 (тот же фикс, что cli-F1), legacy-HIGH-1.
- **Открыто:** 1 HIGH (migrate-HIGH-1 — санитизация `item.id`), 12 MEDIUM,
  20+ LOW, 2 INFO.
- Тестовые прогоны фиксов (по отчётам, `cargo-msvc.cmd`): `gearport-cli` 445-446,
  `gearport-guard` 19, `gearport-legacy` 126+11, `gearport-migrate` 125+5,
  `gearport-ipc` 52, `gearport-agent-core --lib` 969, `gearport-desktop` 1024 —
  все зелёные на своих ветках волны 47.