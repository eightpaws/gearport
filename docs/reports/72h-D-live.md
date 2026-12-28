# 72-D (WP7) — `openlogi migrate` live-прогон на этом ПК

Дата: 2026-12-28 (RTZ 2). Worktree: `D:\work\gearport-wt\w1`, ветка `wave9/w1`.
Сборка/тесты только через `D:\work\gearport\cargo-msvc.cmd` (toolchain
`stable-x86_64-pc-windows-msvc`).

## Что запускалось

Реальный бинарь одного `openlogi` (crate `openlogi` — тонкая обёртка над
`openlogi-cli`; `cargo run -p openlogi-cli` не имеет bin-таргета — см. ниже).

1. `openlogi migrate detect --json` → exit 0
   - G HUB: найден, `settings.db` 90112 B, `header_ok: true`, `user_version: 0`,
     22 страницы @ 4096 B; `settings.db-wal` 4190072 B (есть, учтена в хеше).
   - LGS: найден, 9.04.49, `C:\Program Files\Logitech Gaming Software`,
     `settings_json: true`, `profile_files: 1`, `ghub_devices_json_count: 38`.
   - `conflict_ghub_lgs: true` (обе системы стоят — предупреждение в выводе).
   - `silent_mode_markers`: 0/0.

2. `openlogi migrate plan --json` → exit 0, `ok: true`
   - Таблицы: `data`, `snapshots`; `tables_not_whitelisted: []`.
   - 1 устройство: `g502x_lightspeed` (MOUSE); 1 профиль, слот-маппинг
     g6-g9 → `ButtonId::G6..G9` (verified), g1-g5/g10/g11 → UNMAPPED,
     scroll1/2 → `WheelTilt/Scroll` (inferred).
   - `unmapped_assignments: []`, ошибка в выводе — только №2 (см. ниже).

## Проверка секретов

`secret`/`password`/`token`/`api_key`/`credential`/`private_key` — 0 вхождений
в полном тексте `detect.json` + `plan.json` (14+ КБ). JSON-форма не содержит
полей со значениями секретов; LGS-реестр помечен `secret_values_ignored: 0`.

## Сохранность `settings.db`

SHA-256 до и после обоих прогонов — идентичен:

    27329b32349e5ca0f9a9bc3c6a1c1b24972421a0de89f04fabe71a35ae4166ae  settings.db
    9f2e192b743c53f8d61241b5af25fba9f7592415165730308dcb37e03fa297b4  settings.db-shm
    0df8280cca75a8c187284d480a15bb6c13f3fe932620c0adb2331f9422e8c618  settings.db-wal

Read-only по контракту: ни один файл не создан/не изменён, ни `-wal`, ни `-shm`.

## Тесты

`cargo-msvc.cmd test -q -p openlogi-cli migrate` → 16/16 passed.

## Найденные баги

Без правок кода: поведение соответствует контракту §1.1/§1.2/§7 (exit 0 при
найденном источнике; отчёт и план валидны). Замечание вне зоны правок (не
исправлял, не требует кода):

- `cargo run -p openlogi-cli -- …` падает: `a bin target must be available`.
  Бинарь живёт в crate `openlogi` (см. `crates/openlogi/src/main.rs`),
  `openlogi-cli` — библиотека. Фактическая команда:
  `cargo-msvc.cmd run -p openlogi -- migrate …`. Если нужен прямой
  `run -p openlogi-cli`, это правка `Cargo.toml`/`cmd/`, а не `migrate*.rs`.

Возможная опечатка в задании: `gearport migrate` — фактический бинарь
`openlogi`; зависимости и имена крейтов не менялись.

## Итог

- `migrate detect --json`/`migrate plan --json`: exit 0, валидный JSON,
  секретов нет, `settings.db` не тронут (SHA-256 совпал).
- Прогон и артефакты воспроизводимы; отчёт в `docs/reports/72h-D-live.md`.
- Код `crates/openlogi-cli/src/cmd/migrate*.rs` не менялся — багов в его
  зоне не обнаружено.