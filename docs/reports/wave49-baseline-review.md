# Волна 49: базовый ревью находок (w7)

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w7`, ветка `wave49/w7`
(HEAD `aa7c19c1`). Ревьюер, код не менялся. Облачная модель не
использовалась.

Задача: независимо подтвердить по коду (grep/sed + запуск тестов)
находки `migrate-HIGH-1`, `guard-MED-1`, `guard-MED-2`,
`guard-MED-4` из `docs/reports/bugs-summary.md`,
`bugs-wave46-3-migrate.md`, `wave46-guard-bug-audit.md`.

Метод: поиск по дереву через `grep -n`/`sed -n` (не `read_file`),
точка проверки - HEAD `aa7c19c1`. Тестовые прогоны:

- `cargo test -p gearport-migrate live_rejects_unsafe_item_ids` -
  1 passed (`live::tests::live_rejects_unsafe_item_ids`).
- `cargo test -p gearport-migrate item_id_charset_is_strict` -
  1 passed (`sandbox::tests::item_id_charset_is_strict`).
- `cargo test -p gearport-guard` - 19/19 зелёные.
- `cargo test -p gearport-cli guard` - 17/17 зелёные
  (включая `apply_confirmed_then_rollback_restores_exact_snapshot`).

## Итог одной строкой

| id | Вердикт на HEAD | Файлы и строки |
|---|---|---|
| `migrate-HIGH-1` | **опровергнуто** (уже исправлено в `d8bc374d`, фикс подтверждён тестами) | `Gearport-migrate/src/live.rs:475-493`, `sandbox.rs:733-739, 389-394` |
| `guard-MED-1` | **подтверждено** (открыто) | `gearport-cli/src/cmd/guard.rs:316-323` |
| `guard-MED-2` | **подтверждено** (открыто) | `gearport-cli/src/cmd/guard.rs:30, 146-156, 889-936` |
| `guard-MED-4` | **подтверждено** (открыто) | `gearport-cli/src/cmd/guard.rs:209, 273, 302` |

Итого: 3 подтверждены как открытые баги, 1 опровергнут (фикс уже
в дереве), 0 спорных.

## 1. `migrate-HIGH-1` - опровергнуто (фикс уже в дереве)

### Что было
`bugs-wave46-3-migrate.md` HIGH-1: `sibling_tmp` строил `.tmp`-имя из
`item.id` без санитизации (`Path::with_file_name` не режет `..` и
разделители), план с `id = "..\..\..\evil"` заставлял `apply live`
писать вне песочницы.

### Что на HEAD
Фикс уже в истории (`git log --oneline -S is_valid_item_id` ->
`d8bc374d wave48: fix-migrate-id-sandbox`, коммит - предок HEAD,
проверено `git merge-base --is-ancestor`):

- `crates/gearport-migrate/src/sandbox.rs:733-739` - `is_valid_item_id`:
  только `[A-Za-z0-9._-]`, не пустой, без `..`.
- `crates/gearport-migrate/src/live.rs:475-478` - `sibling_tmp`
  отклоняет `id` через `is_valid_item_id` (`SandboxError::BadItemId`)
  и дополнительно канонизирует родителя цели, требуя лежание внутри
  песочницы (`live.rs:484-492`).
- `crates/gearport-migrate/src/sandbox.rs:389-394` (`extracted_items`):
  единый контроль `id` до записи, общий для живого и песочного
  путей; `apply_live` (`live.rs:159`) и `apply_sandbox`
  (`sandbox.rs:937`) вызывают `extracted_items` до записи.

### Тестовое доказательство (запуск в этом worktree, зелёные)
- `live::tests::live_rejects_unsafe_item_ids` (`live.rs:703`):
  `["..", "a/b", "a\\b", "/abs/path", "nul\0id", "a b"]` - каждый
  даёт `BadItemId`, код 2, каталог применения не создаётся.
- `sandbox::tests::apply_rejects_unsafe_item_ids` (`sandbox.rs:1923`)
  и `item_id_charset_is_strict` (`sandbox.rs:1966`).

### Фикс
Не требуется - фикс уже существует (wave48). Единственный оставшийся
резерв, если `id` всё же попадёт в `.tmp`-имя: в `sibling_tmp` есть
дополнительная проверка канонического родителя цели (уже сделана).

### Тест-кейсы (регрессия уже покрывается, дублировать не нужно;
для полноты можно добавить):
1. `sibling_tmp_rejects_id_with_dotdot` (уже: в `live_rejects_unsafe_item_ids`).
2. `apply_live_rejects_id_with_separator` (уже покрыт).
3. `extracted_items_id_charset_rejects_spaces_and_nul` (уже `sandbox`-тесты).

Вывод: находка была валидна на волне 46, на HEAD закрыта. Статус
«open» в `bugs-summary.md:42` устарел.

## 2. `guard-MED-1` - подтверждено (открыто)

### Где
`crates/gearport-cli/src/cmd/guard.rs`:

```
316:fn rollback(opts: RollbackOptions) -> Result<()> {
317:    let path = match opts.journal {
318:        Some(explicit) => explicit,
319:        None => journal_candidates()
320:            .into_iter()
321:            .find(|candidate| candidate.exists())
322:            .ok_or_else(|| anyhow!("журнал не найден; укажите `--journal <PATH>`"))?,
323:    };
```

`journal_candidates()` (`guard.rs:126-143`) - `[PROGRAMDATA,
LOCALAPPDATA]` в фиксированном порядке; `write_journal` (`146-156`)
пишет в первый писабельный. `created_unix` (`JournalFile`,
`guard.rs:108, 239`) записывается, но ни в `rollback`/`write_journal`
не читается: `grep -n "max_by\|created_unix" guard.rs` - только
сериализация и тесты, сравнения нет.

### Сценарий (из аудита, код подтверждает механику)
1. `apply --confirm` под админом -> журнал в
   `%PROGRAMDATA%\Gearport\guard-journal.json`.
2. позже `apply --confirm` под обычным пользователем (PROGRAMDATA не
   пишется) -> новый журнал в `%LOCALAPPDATA%\Gearport\...`.
3. `rollback` без `--journal` берёт первый существующий = СТАРЫЙ
   (ProgramData) -> откатывает не тот снимок.

### Тестовое покрытие
`journal_candidates_prefer_programdata_then_localappdata`
(`guard.rs:688`) проверяет только порядок кандидатов, не выбор
свежести. Теста на «два журнала на диске -> rollback берёт новый» нет.

### Минимальный фикс
В `rollback` при `--journal`-отсутствии: собрать все существующие
кандидаты, прочитать `JournalFile` каждого, выбрать максимальный
`created_unix` (при равных - более поздний `mtime`). Это одна точка
единственная: `rollback` выбирает файл не по порядку кандидатов,
а по снимку времени.

### Тест-кейсы
1. `rollback_picks_the_newest_journal_by_created_unix` - два журнала
   в `journal_candidates_from(pd, lapp)` с `created_unix` 100 и 200;
   `rollback` читает файл с 200 (проверить по `entries`).
2. `rollback_without_flag_fails_when_no_candidate_exists` - пустые
   каталоги -> ошибка «журнал не найден; укажите `--journal`».
3. `rollback_explicit_journal_wins_over_candidates` - `--journal <f>`
   читается вместо более нового кандидата.
4. `rollback_skips_unreadable_candidate_without_crash` - битый JSON
   в старом файле -> `rollback` берёт читаемый новый (или честная
   ошибка с путями, но не паника).

## 3. `guard-MED-2` - подтверждено (открыто)

### Где
- `crates/gearport-cli/src/cmd/guard.rs:30` - `const JOURNAL_FILE:
  &str = "guard-journal.json"` - ОДИН файл на каталог.
- `guard.rs:146-156` (`write_journal`) и `407-425` (`save`:
  `with_extension("json.tmp")` + `rename`) - перезапись целиком.
- `guard.rs:889-936` - тест `apply_confirmed_then_rollback_restores_exact_snapshot`
  прямо документирует поведение: второй `apply_confirmed` -> «второй
  снимок зафиксирует первичное применение», `rollback` возвращается
  к состоянию после ПЕРВОГО прогона, а не к исходному.

### Сценарий
Clean-реестр -> `apply --confirm` (журнал: `previous=None`) ->
второй `apply --confirm` (журнал: `previous=Some(1)`) ->
`rollback` -> значение равно 1, исходное «не было» потеряно.

### Тестовое покрытие
Нету; существующий тест наоборот фиксирует потерю.

### Минимальный фикс (закрывает и MED-2, и половину MED-1)
Версионировать имя журнала: `write_journal` пишет
`guard-journal-<created_unix>.json` (или в подкаталог), старые
журналы не затираются; `rollback` (см. фикс MED-1) выбирает
максимальный `created_unix`. Альтернатива (дешевле, но слабее):
хранить внутри журнала историю применений (`generations[]`), но
EXACT-возврат к исходному «не было» так не гарантируется.

### Тест-кейсы
1. `second_apply_writes_a_second_journal_file` - два `apply` -> два
   файла, имена не пересекаются.
2. `rollback_after_reapply_restores_original_absence` - цепочка
   apply/apply/rollback -> `previous=None` восстановлено (значение
   удалено), а не `Some(1)`.
3. `journal_files_are_unique_on_same_second` - два быстрых `apply` с
   одинаковым `created_unix`: имена не коллидируют (добавить счётчик
   или `mtime`-суффикс).
4. `rollback_still_honors_explicit_old_journal` - `--journal` со
   старым файлом откатывает к старому снимку (обратная совместимость).

## 4. `guard-MED-4` - подтверждено (открыто)

### Где
`crates/gearport-cli/src/cmd/guard.rs` - три места:

- `209` (`status`): `previous: backend.get(&value.key, &value.name).ok().flatten(),`
- `273` (`apply`, «до»/dry-run): тот же `.ok().flatten()`.
- `302` (`apply`, после `--confirm`): тот же `.ok().flatten()`.

Контракт крейта ошибки НЕ глотает:
`crates/gearport-guard/src/windows.rs:100-115` - `get` для
`NotFound` даёт `Ok(None)`, для прочих (`PermissionDenied` и т.п.) -
`Err`. `windows.rs:216-220` (`only_not_found_maps_to_missing`) это
фиксирует. В CLI любая ошибка чтения превращается в «текущее: нет».

### Сценарий
`status`/dry-run `apply` под учёткой без прав на чтение ключей или
под GPO -> «текущее: нет» для всех записей - недостоверная картина;
`--confirm` при этом упадёт на `plan_policy` (`apply.rs:92` - там
ошибка пробрасывается через `?`), то есть display-путь врёт, а
реальный - нет.

### Тестовое покрытие
`status_accepts_deny_and_json` (`guard.rs:492`) и
`text_status_names_key_and_current_value` (`583`) - только happy
path. Теста на «ошибка чтения != отсутствие» нет.

### Минимальный фикс
В `status()` и в `apply()` (ветки «до»/«после») заменить
`.ok().flatten()` на проброс: `backend.get(...)?` с `context`
(имя ключа + путь), либо `EntryView { previous, read_error: Option<String> }`
и печатать «ошибка чтения: ...» вместо «нет». Минимальный вариант -
проброс `?` (короче всего, ошибки уже типизированы `SetValueError`).

### Тест-кейсы
1. `status_propagates_read_errors` - `MemoryBackend`/фейковый
   бэкенд, чей `get` всегда `Err(PermissionDenied)` -> `status`
   возвращает `Err` с именем ключа.
2. `dry_run_apply_propagates_read_errors` - тот же бэкенд, `apply`
   без `--confirm` -> `Err`.
3. `status_shows_none_only_for_not_found` - `Ok(None)` -> «текущее:
   нет» (регрессия happy path).
4. `status_json_includes_read_error_when_present` - если выбран
   вариант с `read_error`: JSON-поле присутствует при ошибке и
   отсутствует при `Ok`.

## Сводка

- ПОДТВЕРЖДЕНО (открытые на HEAD): `guard-MED-1`, `guard-MED-2`,
  `guard-MED-4` - 3 находки.
- ОПРОВЕРГНУТО (фикс уже в дереве): `migrate-HIGH-1` - 1 находка.
- Тестовый прогон затронутых крейтов на HEAD: `gearport-migrate`
  (точечные), `gearport-guard` 19/19, `gearport-cli guard` 17/17 -
  зелёные.

Замечание по `bugs-summary.md`: строка 42 (`migrate-HIGH-1` «open,
фикс-отчёта нет») устарела - фикс есть (`d8bc374d`,
`wave48-fix-migrate-id.md`).
