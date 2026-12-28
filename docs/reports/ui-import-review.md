# Ревью: UI-мастер импорта (3c9e0229 + IPC PROTOCOL_VERSION 48)

Дата: 28.12.2026. Worktree `D:\work\gearport-wt\w7`, ветка `wave28/w7`.
Объект: коммит `3c9e0229` (`wave27: ui-import-panel`): `Agent::run_migrate`,
`MigrateSource`/`MigrateRequest`/`MigrateResponse`, `openlogi-agent-core::migrate`,
окно `openlogi-desktop::windows::import_wizard`, 24 локали.
Вердикт: ПРИНЯТО (PASS) с незначительными замечаниями ниже.

## 1. Границы IPC (нет shell/HID из UI)

- UI - тонкий IPC-клиент: `RunMigrate` -> tarpc `Agent::run_migrate`. В
  `import_wizard.rs` нет `std::process::Command`, нет записи файлов из
  рендер-пути; `std::process::id()` используется только как часть имени
  дефолтной временной папки, без спавна процессов.
- Все файловые операции исполняются в агенте (`server.rs::run_migrate`
  через `spawn_blocking`) поверх существующей `gearport-migrate`; она HID
  не трогает. `openlogi-desktop` не зависит от `gearport-migrate` - барьер
  структурный, не только по конвенции.
- Заглушка `TestAgent::run_migrate` в CLI-тестах зафиксирована как
  `unreachable!` - попадание миграции в путь захвата профиля невозможно.
- Замечание (низкий приоритет): клиента `openlogi_ipc::Agent` в десктопе
  не проверяется here на `"device"`/`"settings"`; дляМиграции это не
  критично, но единая политика `connect_as(kind)` уже покрывает вопрос.

## 2. Контракт IPC и версионирование

- `run_migrate` добавлен в конец трейта `Agent` - append-only соблюдён,
  `protocol_version` остаётся методом 0. Новые сериализуемые типы
  объявлены в конце модуля, индексы существующих не сдвинуты.
- `PROTOCOL_VERSION` 47 -> 48 корректен: `origin/master` стоит на релизном
  47, значит по правилам `openlogi-ipc/AGENTS.md` версия инкрементируется;
  пин `assert_eq!(PROTOCOL_VERSION, 48)` в `wire_format.rs` обновлён.
- Замечание (главный тестовый пробел): три новых wire-типа
  (`MigrateSource`, `MigrateRequest`, `MigrateResponse`) не покрыты
  байтовыми golden-тестами `wire_format.rs` - обновлён только пин
  версии. Существующие 38 золотых не задеты (позиции не сдвинуты), но
  проект уже практикует golden для недавно добавленных типов (`flow_*`,
  `easy_switch_hosts_and_errors`, `backlight_changes_and_errors`).
  Рекомендация: в фоллоу-коммите добавить `migrate_requests_and_responses`
  в `wire_format.rs`.
- Косметика в истории версий: строка `/// v47:` в `ipc.rs` перезаписана
  (тире заменено на дефис). Безвредно, но историю `vN:`-строк лучше не
  трогать ради стиля.

## 3. Обработка ошибок

- Ответ типизирован: `MigrateResponse { ok, exit_code, json, error }`,
  коды по контракту §7 (0/2/4/5/6); паники в проде нет.
- `RunMigrate::deliver` при `Unavailable` отдаёт `agent_unavailable`;
  `spawn_blocking`-`JoinError` маппится в `exit_code: 2` с сообщением -
  для `JoinError` (паника/выключение рантайма) код 2 (`no source/bad
  path`) слегка совкает по смыслу, но остаётся типизированным и
  не паникующим.
- UI: сентинелы (`agent_unavailable`, `import_wizard.error_missing_sandbox`)
  переводятся через `tr!`, прочий текст из агента показывается как есть -
  допустимо (единственное место показа), но это потенциально
  англоязычный/локализованный системный текст в строке статуса.
- UX-нюанс: `Detect` без источника даёт `ok=false, exit_code=2,
  error=None`; футер в этом случае показывает `status_failed` с кодом 2,
  хотя карточка говорит «не найден». Отчёт мастера обещает «код 2 как
  статус, не ошибка» - частично расходится с разметкой футера.
  Косметика, не баг.

## 4. Пути и песочница

- `Apply`: агент строит план, кладёт его во временный файл
  `%TEMP%\gearport-ui-plan-<pid>-<ts>.migration-plan.json`, вызывает
  `apply_sandbox(&temp_plan, sandbox)`, файл удаляет сразу после вызова.
  Все записи - строго в песочницу: `gearport-migrate::sandbox` до записи
  отклоняет пересечение с реальными конфиг-каталогами
  (`%LOCALAPPDATA%\LGHUB`, `%LOCALAPPDATA%\Logitech`,
  `~/.config/gearport|openlogi`) в обе стороны, абсолютные пути, `..`
  и джамкшены (`ensure_sandbox`, `resolve_target`) - проверено по коду
  библиотеки (`sandbox.rs`, раздел гарантий).
- Замечание (низкий приоритет): при убийстве агента посреди `Apply`
  временный файл плана остаётся в `%TEMP%` (данные - маппинги профилей,
  не секреты по бутерпу `secrets.rs`). Разумная доработка - чистка по
  дропу или `tempfile`.
- UI-дефолт песочницы `%TEMP%\gearport-migrate-<pid>` - безопасно.
- `force: false` и `max_age_hours: 24.0` захардкожены в UI - совпадает с
  поведением CLI; просроченный план даёт код 4 как статус.

## 5. Приватность

- JSON-отчёты и планы содержат имена профилей, модель устройств,
  маппинги кнопок; имена с `serial`/`token`/`password`/`email` и т.п.
  отсекаются бутерпом `secrets.rs` (только имена, не значения) -
  существующий механизм библиотеки, не новый.
- Временный файл плана (см. выше) - единственный новый артефакт на диск
  вне песочки; удалается штатно.
- IPC - локальный сокет, без сети; в судьбе `MigrateResponse` нет
  учётных данных (по построению контракта).

## 6. Паники

- В рендер-пути и парсерах (`parse_detection`, `parse_plan`,
  `parse_report`, `parse_manifest`) - только `unwrap_or`-варианты,
  `expect` лишь в тестах. `this.update(cx, ..).ok()` гасит ответ
  после закрытия окна; `cx.spawn(..).detach()` безопасен (физически
  упавший энтити не рендерится).
- Тесты `agent-core::migrate`: 4/4 (типизированный отказ без манифеста,
  чтение записанного манифеста, `Verify` без состояния - код 2,
  `DetectBoth` всегда отдаёт JSON).
- `import_wizard_command_is_offered_to_the_agent` - доказательство
  существования типа, не раунд-трип; честный комментарий в тесте это
  признаёт.

## 7. Тесты и проверка ревью

Локально через `D:\work\gearport\cargo-msvc.cmd` (ветка `wave28/w7`):

- `test -p openlogi-ipc --test wire_format` - 38 passed, 0 failed.
- `test -p openlogi-agent-core migrate` - 4 passed, 0 failed.
- `test -p openlogi-desktop windows::import_wizard` - 6 passed, 0 failed.
- `test -p openlogi-desktop i18n` - 3 passed, 0 failed.
- `test -p openlogi-ui --test catalog_parity` - 1 passed (ключи
  `[import_wizard]`: 51 в каждом из 24 каталогов; все использованы,
  сравнение `comm` ключей каталога и `tr!`-строки дало пустую разницу).
- `check -p openlogi-agent --all-targets` - ok (сервер и mock-агент).

Замечание: `Apply`/`Verify`/`Rollback` покрыты только на уровне
библиотеки и юнит-парсеров; раунд-трип `MigrateRequest` через настоящий
тараск (`testing::in_memory_agent`) не покрыт - кандидат в фоллоу-тест.

## 8. Итог

Архитектура верная: UI - чистый клиент, решение «шаги импорта исполняет
агент с `gearport-migrate`» имеет своего владельца, граница структурная.
Пробелы - только тестовые (golden для новых типов, раунд-трип) и
косметические (строка `v47:` в истории, `status_failed` для «нет
источника», временный файл плана при падении агента). Ни один из пунктов
не блокирует коммит.