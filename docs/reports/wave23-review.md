# Ревью волны 23 (28.12.2026, ветка w5)

Диапазон: `2c41568d..69473ea0` (17 коммитов: 9 прямых + 8 merge).
Метод: `git show/diff` по каждому коммиту, `git grep` по дереву,
`cargo-msvc.cmd test -p gearport-legacy -p gearport-guard -p gearport-qa
-p openlogi-cli` (все юнит-тесты зелёные, 0 падений),
`cargo-msvc.cmd fmt --all -- --check` — зелёный.
Код не менялся; волна на 100% тесты/доки/форматирование.

## 1. Короткий вердикт

**Critical: нет. High: нет.** Волна не ввела ни одного нового
продакшн-дефекта. Единственное семантическое изменение кода —
`camera_audio_sections` (см. 2.1): убраны `#[must_use]` и
`.expect(...)` внутри, добавлен `Result` + `?` в вызывающем
`run()` — это улучшение (ошибка сериализации больше не паникует),
покрыто тестами и компилируется.

**Утечки (главная находка):** `Greensneak` / `C:\Users\...`
присутствуют в 26 файлах репозитория (53 вхождения), включая
`cargo-msvc.cmd:4` (`PATH=C:\Users\Greensneak\.cargo\bin;%PATH%`),
`tools/ghub_probe.py:29`, `tools/migrate_plan.py:688`,
`crates/gearport-migrate/src/sandbox.rs:617` (в комментарии).
Коммит `c7f2f7ed` (leak-scan) сам это фиксирует и классифицирует
как среднюю значимость (путь хоста, не ключ). Секретов (ключи,
токены, приватные ключи) в `tools/`, `scripts/`, `crates/`,
`Cargo.toml` не найдено (проверено `git grep` по
`password|secret|api_key|BEGIN (RSA|OPENSSH) PRIVATE`).

## 2. Разбор по коммитам

### 2.1 `a51297f0` fmt-clippy-all — единственное изменение кода

- `crates/openlogi-cli/src/cmd/devices.rs::camera_audio_sections`:
  было `-> serde_json::Value` с `#[must_use]` и `.expect(...)`
  внутри; стало `-> Result<serde_json::Value>`, вызов в `run()`
  через `?` (строка 269). `#[must_use]` для `Result` не нужен —
  корректно убран.
- Прогон тестов: все затронутые крейты — зелёные.
- Волна сама заявляет «3 ошибки `expect_used` в `devices.rs`» —
  да, и они по-настоящему закрыты переводом на `Result`, а не
  подавлением — классический анти-паттерн (`expect_used`)
  устранён честно.
- Остальное — форматирование (`gearport-legacy`,
  `gearport-guard`, `fixture_manifests.rs`) + `#![expect(...)]`
  с `reason` — легитимно по правилам репозитория (это не
  `allow`).

### 2.2 `c7f2f7ed` leak-scan

`docs/reports/leak-scan.md` сам по себе не утечка: он
классифицирует уровни и указывает, что не коммитить. Его
собственные ссылки на пути вида `D:\work\gearport-wt\w*` и
идентификаторы `@session:review-...` — хост-идентификаторы и
пути рабочего дерева, не секреты.

Вывод: утечка не новая (существовала до волны), волна её
задокументировала, но не устранила — открытая задача вне кода
(см. таблицу).

### 2.3 `170a5dec` qa-corrupt-replay

Новые тесты `crates/gearport-qa/tests/corrupt_replay.rs` и
`g710_replay.rs` — детерминированные коррапционные лейны для
Legacy-декодеров. `#[expect(clippy::expect_used, reason=...)]`
в интеграционных тестах легитимен (тест-файл = отдельный
test-only крейт). Все тесты прошли, риска нет.

### 2.4 `0f31356f` release-verify

`build-release.log` в корне — новый файл: полные пути
`D:\work\gearport-wt\w4\...`, предупреждения MSVC-компилятора
(WW60313, CRT headers), имя бэкенда `ca466e1e`. Не секрет, но
лог сборки в коммите — гигиенический шум; кандидат на
`.gitignore`. Не блокер.

### 2.5 `42a21ed2` receiver-spec-update

Спека `docs/specs/receiver-pairing-protocol.md`. Выборочно
сверено с кодом: `RECEIVER_INDEX = 0xff` (`pairing.rs:67`),
`BOLT_DISCOVERY = 0xc0` (`pairing/registers.rs:11`),
`PAIRING_SUB_REGISTER_BASE = 0x50` (`pairing/requests.rs:37`),
`slots.rs` существует. Спецификация не противоречит коду.
Замечание: таблица байтов `BoltPair`/`UnifyingLock*` в §1.1
описывает формат запроса; при кодировании сверять с `Encode`
в `requests.rs` (в спеке нет литералов поля энтропии — не
блок).

### 2.6 `c911de2d` review-wave22, `18911c56` high-status, `53b6f4a1`
acceptance-wave22, `32c8a78f` readme-update, `42a21ed2`-частично

Документация. Проверен факт из `high-findings-status.md`:
`crates/openlogi-desktop/build.rs:40` содержит
`cargo:rustc-link-arg=/STACK:8388608` (и `-Wl,--stack,8388608`
для не-MSVC) — High-находка про стек 8 МБ реально закрыта.
`README-GEARPORT.md` — документация, риска нет.

## 3. Итог

| № | Что | Категория | Действие |
|---|---|---|---|
| 1 | 26 файлов репозитория содержат `C:\Users\Greensneak\...` (`cargo-msvc.cmd:4`, `tools/*.*py`, `sandbox.rs:617`, доки) | Утечка пути хоста (средняя) | Вынести в env/`CARGO_HOME` или зафиксировать как принятое; вне зоны этой сессии |
| 2 | `build-release.log` в корне репозитория | Гигиена (низкая) | `.gitignore` / убрать из трекинга |
| 3 | `@session:review-*` в доках | Не секрет | OK |
| 4 | Секреты/ключи/токены | Не найдено | — |

**Вердикт: волну 23 можно мержить.** Критических и высоких
дефектов нет; реальная открытая задача — накопленные хост-пути
в файлах репозитория (не регрессия волны, задокументировано в
её собственном leak-scan).