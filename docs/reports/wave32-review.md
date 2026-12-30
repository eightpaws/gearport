# Ревью волны 32 (develop 6a5f62f7 + фиксы 7/8-байт)

Дата: 2026-12-29. Зона: `cec20097..93ba7527` (77 файлов, +3590/−269):
guard-registry (`a6e8c3b3`), guard-cli (`083380eb`), g710 game mode/control/write,
g710 IPC+agent (`22ca7000`), g502 UI, фиксы интегратора (`3e054e57`,
`b66a692e`, `93ba7527`). Receiver-pair в волны 32 не входит: в истории
`a80bfe1c` (wave18), `7f3e0ce2` (wave19), `d8f27873` (wave21) — подтверждено
`git log`.

## Вердикт

Код команды в целом качественный: ipc-расширение корректное (новые типы
дописаны в конец, `PROTOCOL_VERSION` поднята 48→49 в том же изменении,
`wire_format`-тесты запинены на 49), гейты подтверждения и лимитов
закрыты, паник в продакшн-пути g710/legacy нет. Найден один **HIGH**
(архитектурный разрыв в реестровом бэкенде CLI), один **MEDIUM**
(неидемпотентный `remove` в том же бэкенде) и один **MEDIUM**-документарный
(саморечивое противоречие в докстринге `encode_game_mode`).

## HIGH-1: усиленный бэкенд реестра не подключён; CLI-бэкенд без allowlist

`gearport-guard::windows::WindowsRegistryBackend` (`windows.rs:85-133`)
корректно проверяет пару `(key, name)` против allowlist `default_policy`
перед каждым `get`/`set`/`remove` (`check` → `policy_subpath`, окно
документировано, тесты `allowlist_accepts_decided_policy_pairs` /
`non_policy_path_is_refused_before_registry` покрывают).

Но `grep -rn "WindowsRegistryBackend" crates/gearport-cli crates/gearport-agent*`
пуст: усиленный бэкенд не используется нигде. CLI (`gearport-cli/src/cmd/guard.rs:395-460`)
реализует собственный `live::WindowsBackend`, который проверяет **только
префикс `HKLM\`**. Отсюда два следствия:

1. `rollback --journal <путь>` принимает произвольный JSON-файл
   (`guard.rs:300-315` → `JournalFile::load` — чистый `serde_json::from_str`
   без валидации) и через `rollback_journal` (`apply.rs:84-95`) пишет/удаляет
   **любые** ключи `HKLM\...` под правами повышения. То есть защитный слой
   «политика решает только свой ключ» (§12) на живом пути CLI отсутствует;
   он держится только на честности самого файла журнала, который CLI же и
   записал. Отчёт `0.1.0-guard-registry.md` сам признаёт: «бэкенд не
   подключён к агенту/CLI» — но тогда в зоне риска именно CLI-путь, и
   расхождение двух бэкендов (усиленный не подключён, живой без
   allowlist) следует устранить в следующей волне: либо подключить
   `WindowsRegistryBackend` в CLI, либо добавить `check/policy_subpath`
   в `live::WindowsBackend`.

## MEDIUM-1: `WindowsBackend::remove` неидемпотентен

`guard.rs:449-458`: ошибки `delete_value`/`open_subkey` мапятся в
`SetValueError`, в том числе `NotFound`. В `WindowsRegistryBackend::remove`
(`windows.rs:119-133`) тот же случай мапится в `Ok(())` («Не было - уже
«нет»: идемпотентный откат §9»). В CLI-бэкенде откат по значению, которое
«отсутствовало до применения», упадёт первой же попыткой — откат партии
обрывается на середине.

## MEDIUM-2: докстринг `encode_game_mode` противоречит коду и тестам

`gearport-legacy/src/encode.rs:96-104`: «The live G710+ answers with this
8-byte frame; the former 7-byte layout (`... ff ff`) is rejected by the
decoder and never produced here». Фактически: `GAME_MODE_REPORT_LEN = 7`
(`game_mode.rs:17`), `encode_game_mode` возвращает 7-байтовый
`05 [state] 19 49 51 ff ff`, `decode_game_mode` (`game_mode.rs:51-77`)
принимает **и 7, и 8** байт, а тесты `writer.rs`/`encode.rs` запинены на
7-байтный write-кадр («05 [state] 19 49 51 ff ff»). Это артефакт сшивки
фиксов w3+w4 (`3e054e57`): поведение кода и тестов согласовано и верно,
но комментарии в `encode.rs` надо переписать — сейчас они вводят в
заблуждение любого, кто читает frame-контракт по докстрингу.
`control.rs:404-407` и `game_mode.rs:38-45` сформулированы правильно.

## Проверено и признано корректным

- **IPC**: `G710Request`/`G710Response`/`G710CommandError` дописаны в конец
  `ipc.rs`; `PROTOCOL_VERSION: 48→49` в том же изменении; `wire_format.rs`
  запинен на 49; `run_g710` в `server.rs:618-628` обёрнут в `spawn_blocking`,
  ошибка джобы деградирует в `G710CommandError::Device` — без паники.
- **Гейт подтверждения**: `write_gate` (`g710.rs:101-112`) отказывает до
  кодирования при `confirm: false`; тест `unconfirmed_writes_are_refused_before_the_device_opens`
  покрывает отказ до обращения к устройству; в CLI `confirm_write_gate` стоит
  первым делом каждого write-сабкаманда (`g710.rs:158-167`).
- **Лимиты**: LED-нибл > `0x0f` отклоняется в `leds_intent`; таблица
  remap > 6 ключей отклоняется `WritePlan::new` → `WriteError::Encode`
  (`over_capacity_remaps_are_refused_by_the_encoder`); слой вне M1-M3 —
  `profile_layers_outside_m1_m3_are_refused`.
- **Паники**: `unwrap()/expect()/panic!` в продакшн-коде `g710.rs`,
  `control.rs`, `writer.rs`, `guard.rs` отсутствуют (проверено отсечкой
  по `#[cfg(test)]`).
- **Порядок сессии**: `session_rank` строит порядок Remap→Backlight→Leds→
  GameMode (`writer.rs:100-107`), game-кадр в конце; `run_session`
  (`control.rs:487+`) делает pre-state, построчную верификацию и откат.
- **g502 UI**: `dpi_actions_supported = caps.dpi_gestures || caps.pointer`
  с документированным обоснованием, анти-регест 0.1.0-g502-ui.md совпадает
  с кодом.

## Верификация

Тесты (MSVC, `D:\work\gearport\cargo-msvc.cmd`, `--offline`):
`gearport-guard` 15/15, `gearport-legacy` 93+5+3, `gearport-agent-core` 969,
`gearport-cli` 384, `gearport-ipc` 11+41, `gearport-desktop` 973 — все
прошли.

## Рекомендации (вне зоны правок этого ревю)

1. Подключить `WindowsRegistryBackend` в CLI или дублировать `check()` в
   `live::WindowsBackend`; валидировать записи журнала при `load`.
2. Сделать `WindowsBackend::remove` идемпотентным по `NotFound`.
3. Переписать докстринг `encode_game_mode` под фактический 7/8-байтный
   контракт (7 — write, 8 — ответ GET).