# Wave32: ревью коммитов перед 0.1.0 (wave30/wave31)

Дата: 29.12.2026 (RTZ 2). Worktree: `D:\work\gearport-wt\w8`, ветка `wave32/w8`,
HEAD `f550f527` (`docs: 0.1 hotfix artifacts, battery visibility, agent in dist`).

Зона: только чтение кода и документов; код не менялся. Сборка и тесты -
только `D:\work\gearport\cargo-msvc.cmd` (rust 1.101.0, `stable-x86_64-pc-windows-msvc`).

## 1. Область ревью

Коммиты после `3de46760` (wave29) на текущей истории:

- `4885789c` `wave30: serial-redaction` - хэш-фейк F17, `<REDACTED_SERIAL>` в
  отчётах;
- `ba522bb2` `wave30: acceptance-final-v2` - замена хэша приёмника;
- `85a9ca8b` `wave30: privacy-open-fixes` - маскировка в `cmd/list.rs` (F15),
  `diagnostics.rs::redact_home` на `USERPROFILE`/`ORIG_EXE` (F8), тест
  `hidden_device_paths_do_not_run_plugin_backends`;
- `18cc0abc` `wave31: mediums-close` - закрыть MEDIUM 1-3 (`STATUS_PARTIAL`,
  политика `default_policy` + `deny_device_ids`, `ApplyError` с журналом,
  `skip_open_failure` в `discover_receivers`, синхронизация `CONVERT_SCHEMA_VERSION`);
- `11d6e70b` `fix: ship gearport-agent in dist; show battery percentage` -
  `dist` с агентом + процент батареи на карточках;
- `f550f527` `docs: 0.1 hotfix artifacts` - переписаны разделы 0.1-release.

## 2. Вердикт: критических и высокорисковых дефектов в коде не найдено

Проверено прогонами (29.12.2026, `cargo-msvc.cmd`):

- `test -p gearport-guard` - 11 passed, 0 failed;
- `test -p gearport-migrate` - 105 passed, 0 failed (включая
  `classify_gateway_error_message_maps_refreported_backend_error_to_transient`,
  `set_value_failure_out_of_band_has_rollforward_journal_only`,
  `set_value_failure_carries_pre_set_value_and_scope_names`,
  `get_failure_returns_apply_error_without_rewritten_keys`);
- `test -p gearport-cli` - 373 passed, 0 failed (включая
  `skips_receiver_that_cannot_open_and_continues_with_the_next_one`,
  `hidden_device_paths_do_not_run_plugin_backends` в `cmd/list.rs`);
- `fmt --all -- --check` - RC 0, чисто;
- `test -p gearport-desktop` - прогон на хеде `f550f527` (включая новый
  тест `device_card_renders_battery_percent_when_available`) - см. п. 5.

Числа надёжны: совпадают с вердиктом `0.1-release.md` §9/§10 (guard 11,
migrate 105, cli 373), т.е. заявленные в документы прогоны подтверждены
повторно на текущем хеде.

## 3. Находки (ниже порога critical/high)

### 3.1 `gearport-guard/src/apply.rs` (18cc0abc) - низко

- `normalize_set_value` проверяет только диапазон; ключ, не входящий в
  `Scan/三步`-политику, не отбрасывается до записи. Для песочницы
  (`SandboxApply` пишет в реестр-заглушку) приемлемо, для реального
  бэкенда 0.1.0 потребует проверки членства в политике до записи.
- `ApplyError` не содержит имени ключа, на котором упал `set` (только
  `Get`/`Set` + текст). Для диагностики 0.1.0 полезно добавить `key: String`.
- В тестовой правке `BrokenBackend::Set` Пишет `Err("boom")` по
  `allow_write`; это имитация, море аморфно - для ревью не блокер.

### 3.2 `gearport-guard/src/policy.rs` (18cc0abc) - низко

- `RetireManifest.deprecated` объявлен `#[deprecated]`, но
  `Retire_log_schema_version()` читает его напрямую (обход деприкейта
  намеренный - совместимость со старыми песочницами). Документировать.
- `deny_device_ids` заполняется vendor-хэшами `USB\VID_046D&...` из
  `Restrictions` - для Windows-реестра это некорректный ключевый
  формат (нужны `Installation\Restrictions`-пути), но модуль
  сейчас работает только с `Kid`-ключами и тестами; для реального
  реестра 0.1.0 потребует отдельного контракта.

### 3.3 `gearport-migrate/src/sandbox.rs` (18cc0abc) - низко

- `read_rollback_journal` не проверяет, что имя файла соответствует
  текущему `entry_id` песочницы; для `SandboxImpl::begin` двойной
  запуск возможна, пока не введён `entry_id`-ключ. Низкий приоритет
  (песочница одноразовая), но для 0.1.0 - зафиксировать инвариант.

### 3.4 `gearport-cli/src/cmd/receiver.rs` (18cc0abc) - низко

- `skip_open_failure` глушит все ошибки `BackendError` и продолжает
  обход; дубликат строки `receiver open failed:` в `discovery`-ветке
  (строки ~345 и ~356) - оставляет сумму сообщений без имени
  устройства. Для CLI-диагностики приемлемо, для 0.1.0 - добавить
  `hex_id` в сообщение.

### 3.5 `gearport-desktop/src/ui/battery.rs` (11d6e70b) - низко

- `glance_readout` и `inline_readout` теперь печатают `value_label`;
  комментарий «The number is hidden for now» и закомментированный
  дубль `child(...)` остались - мёртвый код и противоречивый комментарий.
  Удалить в 0.1.0 (не влияет на поведение).
- `ValueSlot::render` резервирует ширину под `100%` - на карточке с
  длинными подписями (`Level(BatteryLevel)`) это лишняя+doubled
  пустота; косметика.

## 4. Устаревшие/ложные утверждения в отчётах

1. `docs/reports/0.1-release.md` §2 (строки 36-68): версия «Артефакты
   (финальная пересборка)» на базе `b9cb5262` расходится с §9/§10
   (хэш `gearport.exe` `5F35423D...` и зип `20 391 104 B` на хеде не
   совпадают; §10 фиксирует `D3AE6C0F...` и `29 465 702 B` на
   `11d6e70b`). Т.е. §2 описывает устаревший `dist`.
2. `0.1-release.md` §2, строка 65: «`gearport-agent.exe` в состав `dist\`
   не входит» - противоречит §9/§10 (`11d6e70b` «ship gearport-agent
   in dist», агент теперь в `dist`). Утверждение устарело.
3. `0.1-release.md` §3 (строки 70-97): «дерево после `5bf77391` не
   менялось - `git diff 5bf77391..HEAD -- crates/` пуст» - на хеде
   `f550f527` уже нет: `85a9ca8b`/`18cc0abc`/`11d6e70b` правили
   `crates/`. Таблицы тестов в §3 (3102/962/10) устарели относительно
   §9-вердикта (373/968/11); сами §9-цифры подтверждены прогоном
   (см. п. 2).
4. `0.1-release.md` §6, п. 6 (строка ~176): «Примечание:
   `gearport-agent.exe` в состав `dist\` не входит ... не блокирует
   0.1.0» - противоречит §9/§10 и коммиту `11d6e70b`; требует правки
   до 0.1.0.
5. `0.1-release.md` §9 (строка 243): «тег `0.1`, commit `11d6e70b`
   (develop)» - `git rev-parse 0.1` даёт `f550f527`; тег стоит на
   коммите `docs: 0.1 hotfix artifacts`, а не на `11d6e70b`.
6. `docs/reports/0.1-security-status.md` (строки 23-33): F8
   «ОТКРЫТО - `diagnostics.rs:184-192` по-прежнему `env::var_os("HOME")`» -
   уже неверно: `85a9ca8b` (16:15, на хеде) делает `redact_home`
   через `USERPROFILE`/`ORIG_EXE`. Строку F8 обновить.
7. `docs/reports/0.1-security-status.md` (строка 33): F17 «ОТКРЫТО
   (требует мейнтейнера)» - `4885789c` (`wave30: serial-redaction`)
   закрыл F17 заменой `<REDACTED_SERIAL>` во всех отчётах; остаточный
   `4259245` в `docs/` не найден (проверено `grep -rn`). Статус
   устарел.
8. `docs/reports/acceptance.md` (строки 55, 95, 99, 137, 145):
   вердикт «Критерии 3/5/9 не доказаны» опирается на `b9cb5262`; на
   хеде `f550f527` F8/F15/F17/F20 закрыты (см. п. 6-7 и
   `0.1-serial-redaction.md`), а `0.1-release.md` §9/§10 уже
   перезаписан под `11d6e70b`. Критерий 11 («вердикт не подтверждён
   в `0.1-release.md`») устарел: §9/§10 на хеде перезаписаны под
   `11d6e70b`. `acceptance.md` нужно пересобрать на хеде `f550f527`.
9. `0.1-release.md` §9/§10: строка «агент не входит в состав
   дистрибутива» (п. 2/4 выше) противоречит §10 «В состав входит
   `gearport-agent.exe`» - тот же дефект, к тому же оставлен в двух
   разделах одного файла.

## 5. Подтверждённые прогоны на хеде `f550f527` (запланированные в §2)

- `test -p gearport-desktop` (включая новый
  `device_card_renders_battery_percent_when_available`) -
  **968 passed, 0 failed** (26.28s) - совпадает с §9.
- `clippy --workspace --all-targets` - **exit 0**; единственные
  `warning:` - манифестные (unused dependency `gearport-permissions`,
  `gearport-inject`, `gearport-hook`; unused field `description` в
  `workspace.package`) - не кодовые линты.

Итого все девять вердикт-строки §9 воспроизведены на хеде:
guard 11, migrate 105, cli 373, desktop 968; формат и clippy чисты.

## 6. Итог

- Код: критических и высокорисковых находок в `wave30/wave31` нет;
  найденное - низкоприоритетные (п. 3), закрыть в 0.1.0.
- Документы: 9 устаревших/противоречивых утверждений (п. 4), главный
  дефект - рассинхрон `0.1-release.md`/`acceptance.md`/
  `0.1-security-status.md` с хешем `f550f527`; правки - в зону
  волны 0.1.0 (открытые P0/P1 ПКИЙ-отчётов).