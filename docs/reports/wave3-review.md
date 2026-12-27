# Ревью wave3 (до fadb91ed)

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w5`, ветка `wave4/w5`.
Метод: чтение диффа каждого коммита + фактические прогоны через
`D:\work\gearport\cargo-msvc.cmd` (см. раздел «Чем проверено»).

## Объём

Восемь коммитов wave3 (без merge-коммитов; все три merge-коммита
`bd7a1723`/`e14b31c4`/`fadb91ed` — чистые, без evil-merge контента):

| Коммит | Тема | Что тронул |
|---|---|---|
| `71d56014` | wp1-qa | новый крейт `crates/gearport-qa` + членство в `[workspace]` |
| `9af7418f` | devinfo-contract | `docs/specs/devinfo-contract.md` (~243 строки) |
| `5405db48` | review-wave2 | `docs/reports/wave2-review.md` |
| `ada25b1f` | wp0-paths | `brand.rs` (APP_ID), `paths.rs` (переименование каталогов) |
| `85643cee` | wp2-devices | `crates/openlogi-cli`: `devices --json` |
| `71015f0c` | g710-hidpp10-ids | `docs/specs/g710-hidpp10-ids.md` |
| `81b16783` | g710-spec-review | `docs/reports/g710-spec-review.md` |
| `ebb6e426` | fixtures-review | `docs/reports/fixtures-review.md` |

## Вердикт

FAIL по одному HIGH-регрессу (красный тест, уронивший CI-гейт) и одному
HIGH-контрактному расхождению. Остальное — medium/low, правки не блокирующие,
но желательные. Код wave3 в целом аккуратный: тесты на новые пути и
фикстуры настоящие, зелёные; мердж-коммиты чистые; секретов нет.

## HIGH-1. `ada25b1f` сломал xtask-тест `a_dev_bundle_fails_production_verification`

Факт, проверен прогоном (не только чтением):

    D:\work\gearport\cargo-msvc.cmd test -p xtask a_dev_bundle_fails_production_verification
    -> FAILED
    panicked at xtask\src\commands\macos\bundle\identity\tests.rs:115:5:
    the error must name the dev identity it found and the channel it wanted,
    got: app: CFBundleIdentifier is Some("org.gearport.gearport-dev"),
    expected "org.gearport.gearport" on the production channel

Причина: `ada25b1f` поменял `brand::APP_ID` с `org.openlogi.openlogi` на
`org.gearport.gearport`. `Channel::Dev::identity()` (`identity.rs:161`) давно
выводится из `brand::dev_id(&brand::APP_ID)`, поэтому код возвращает
`org.gearport.gearport-dev`, а тест в `xtask/src/commands/macos/bundle/identity/tests.rs:116`
по-прежнему хардкодит `"org.openlogi.openlogi-dev"`.

Влияние: `.github/workflows/ci.yml:324` — `cargo test --workspace --exclude
openlogi-desktop` — гейт краснеет на Linux и macOS-раннерах. Соседние тесты
того же модуля (`stamping_a_channel_makes_it_verify`,
`a_shipped_bundle_fails_dev_verification`) зелёные: они сверяются с фактическим
выводом `verify`, а не с литералом.

Правка (одна строка в тесте, xtask уже импортирует `openlogi_core::brand`):

    let dev_id = brand::dev_id(&brand::APP_ID);
    assert!(
        error.contains(&dev_id) && error.contains("production"),
        "..."
    );

Так тест перестаёт зависеть от конкретного значения APP_ID (это и есть
«единственный источник решения» по AGENTS.md). Альтернатива — заменить
литерал на `"org.gearport.gearport-dev"`, но это повторит ту же ловушку при
следующем ребрендинге.

Замечание по зоне: файл теста лежит вне зоны `wp0-paths`, но коммит `ada25b1f`
его появился в игре — чинить нужно именно в xtask-тесте (или в коммите,
который трогает брендинг).

## HIGH-2. `devices --json` противоречит своей же спецификации волны

`9af7418f` (`docs/specs/devinfo-contract.md`) написан в той же волне и раньше
`85643cee`, и сам называет себя целевым контрактом `devices --json`, но
реализация расходится с ним дважды:

1. Приватность (§4, `devinfo-contract.md:150-171`): по умолчанию
   `serial: null`, `unit_id: null` и `"private_suppressed": true` в обложке;
   флаги `--include-private` / `--redact-serial`; `ReceiverInfo.unique_id`
   «в контейнере Diagnostics исключён намеренно и в контракт `devices[]`
   как поле не выводится». В `85643cee` всё наоборот: `DeviceRow.serial`
   всегда заполняется из `DeviceModelInfo::serial_number`,
   `StandaloneDevice::serial_number` и `CameraModelInfo::serial_number`
   (`devices.rs:156`, `175-178`, `195`, `213`), а `devices.rs:156` кладёт в поле
   `serial` сам `ReceiverInfo::unique_id` — тот самый серийник приёмника,
   который §4 запрещает выводить. Флагов `--include-private` /
   `--redact-serial` и поля `private_suppressed` в коде нет вообще.
2. Обложка (§1-2): спецификация обещает `{schema_version, ok,
   data: {devices: [...]}}` и `private_suppressed`; `85643cee` печатает
   плоский `{schema_version, source, count, devices}` без `ok`/`data`.

Итог: два документа одной волны договорились о разных вещах, и ни один не
победил. Для спецификации это критично: она сама обещает, что приватные
поля не попадают в вывод по умолчанию (§1, строка 71: «Приватные поля
(серийники) не попадают в вывод по умолчанию (§4)»), а сейчас код
печатает серийники по умолчанию.

Правка (выбрать одно, зафиксировать в PR волны):

  (а) Довести `devices --json` до §4: по умолчанию `serial`/`unit_id` =
      `null` + `"private_suppressed": true` в обложке; флаг
      `--include-private` для явного разрешения; `ReceiverInfo.unique_id`
      убрать из `devices[]` (в секцию `receivers` или вовсе); обложка
      `ok`/`data`.
  (б) Переписать `devinfo-contract.md` так, чтобы он описал реально
      поставленный `85643cee` (плоский формат, сериальники видны), и
      явно зафиксировать решение по приватности.

## MEDIUM-1. `config_path()` читает legacy, но миграции нет — стейт разошёлся

`ada25b1f` (`paths.rs:227-253`) оставил чтение `~/.config/openlogi/config.toml`
при наличии «старого» файла, но не переносит его. При этом:

- чтение и запись конфига идут через `paths::config_path()`
  (`crates/openlogi-core/src/config/file.rs:133`, `296`) — то есть при
  наличии старого файла старый файл остаётся истиной навечно;
- `LockFile` (`crates/openlogi-core/src/single_instance.rs:101`),
  `RuntimeDir` (`paths.rs:317-333`, используется в
  `crates/openlogi-agent/src/input_monitoring.rs:137`), `data_dir()` и
  `state_dir()` (`paths.rs:254-269`) уже смотрят в `gearport/`.

Итог: после апгрейда конфиг живёт в `openlogi/`, а локи/трей/рантайм — в
`gearport/`. Ничего не ломается, но и сходимости нет; любой, кто ищет
«где теперь конфиг», получит два ответа. Это осознанный хвост волны, но
он не задокументирован в коде как решение.

Правка (на выбор владельца): либо однократная миграция при старте
(скопировать `config.toml` + логи в `gearport/`, логнуть), либо явная
заметка в `paths.rs` и `DEVELOPMENT.md`, что `openlogi/` остаётся
постоянным для конфигов. Сейчас — ни то, ни другое.

## MEDIUM-2. Два xtask-теста падают из-за глобальных git-хуков хоста

`D:\work\gearport\cargo-msvc.cmd test -p xtask` даёт 200/203 зелёными;
красные ещё два — `release::checkout_version_bump::tests::{
manifest_history_finds_a_nonstandard_version_bump,
release_commit_subject_wins_over_manifest_history}` — падают на
`git commit --quiet --message "manual version bump"` внутри фикстур-репо
(ExitStatus 1). Локальный `git commit` в аналогичной тестовой директории
проходит (проверено вручную), но тестовая фикстура попадает под глобальный
`core.hooksPath` хоста (`D:/Programs/hermes/scripts/git-hooks`, ветка
«создай ветку… исключение для docs:, chore:, release: и merge»), который
отвергает «неконвенальные» сообщения в фикстуре.

Это не регрессия wave3 (модуль не тронут, последний коммит `fe60c43f`),
но хрупкая фикстура: на любой машине с политикой хуков тесты красные.
Правка: в `commit()` фикстуры добавить `--no-verify` (или запускать
`git -c core.hooksPath= commit …`), чтобы тест не зависел от хоста.

## LOW

- `brand.rs:186` — комментарий «does not include the `openlogi`
  subdirectory» устарел (каталог `gearport`); `paths.rs:259`, `paths.rs:268` —
  комментарии `$XDG_DATA_HOME/openlogi`, `$XDG_STATE_HOME/openlogi` — код
  возвращает `gearport`.Doc-rot в файлах, переименованных этой же волной.
- `crates/gearport-qa/src/lib.rs:209-220` — `corpus_ids()` глотает ошибку
  `read_dir` и возвращает пустой лист: без коррепуса `every_repository_specimen_replays`
  проходит вакуумно. Правка: `expect()`/явная ошибка «корпус не найден».
- `cargo test -p gearport-qa` — 6/6 зелёные; в отчёте волны
  (`docs/reports/72h-C-w3.md`) заявлено, что всё зелёное, — но про
  xtask-гейт (HIGH-1) в отчёте не сказано.
- `brand.rs:51` `DEV_APP_DIR = "openlogi-dev"` — осознанно заморожено
  (комментарий), при том что продакшн-идентификатор теперь
  `org.gearport.gearport`. Смешение неймспейсов (процессы `openlogi-*`,
  идентификатор `org.gearport.*`) — будущий источник путаницы; зафиксировать
  в `DEVELOPMENT.md`.
- `gearport-qa` `send()` пересчитывает `request_key(&exchange.request)` на
  каждый посыл — O(n·m) на длинной сессии; не баг, но кэш в
  `ExchangeMatch` был бы дешевле.

## Зоны и секреты

- Кодовые правки волны: только `brand.rs`, `paths.rs`, `gearport-qa`,
  `cmd/devices.rs` + `Cargo.toml` (членство в `[workspace]`). Зоны не
  нарушены; крейты не переименованы; ветка `wave4/w5` не переключалась,
  ничего не запушено и не смержено.
- `grep -rniE 'api[_-]?key|token|password|secret|bearer|ghp_|sk-'` по всем
  файлам волны — совпадений нет.
- Merge-коммиты `bd7a1723`/`e14b31c4`/`fadb91ed` — чистые (нет изменений
  относительно всех родителей).

## Чем проверено (реальные прогоны)

Все команды из `D:\work\gearport-wt\w5` через `D:\work\gearport\cargo-msvc.cmd`:

- `test -p openlogi-core` — 519/519 зелёные, включая новые `paths::*`.
- `test -p gearport-qa` — 6/6 зелёные (`every_repository_specimen_replays`
  гоняет настоящий корпус `crates/openlogi-fixture/tests/data/cassettes`).
- `test -p openlogi-cli devices` — 18/18 зелёные.
- `test -p xtask` — 200/203; 3 красных: 1 — HIGH-1 (`a_dev_bundle_fails_production_verification`),
  2 — MEDIUM-2 (хостовые git-хуки).
- `clippy -p gearport-qa -p openlogi-cli --all-targets` — чисто;
  Единственное предупреждение — `workspace.package.description` не
  используется (существовавшее до волны).
- Вручную: `git commit` в чистой тестовой директории — проходит —
  для атрибуции MEDIUM-2.

## Итог

Волна в целом рабочая, но не должна уходить в develop в текущем виде:
минимум — чинить HIGH-1 (одна строка в xtask-тесте) и HIGH-2 (решение
владельца: довести CLI до контракта или переписать контракт). MEDIUM/LOW —
в бэклог волны.