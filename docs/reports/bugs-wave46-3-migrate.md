# Bugs wave46-3: глубокый аудит `gearport-migrate` (live/rollback/пути) и CLI `migrate`

Дата: 2026-12-29. Ветка: `wave47/w6`. Зона: `crates/gearport-migrate`
(live.rs, options_plus.rs, lib.rs, sandbox.rs, rollback_manifest.rs) и
`crates/gearport-cli/src/cmd/migrate.rs`. Код НЕ менялся.

Верификация:

- `cargo test -p gearport-migrate` — 125 + 5 тестов, все зелёные.
- `cargo test -p gearport-cli migrate` — 66 тестов, все зелёные.
- Пути/переполнения проверены отдельными rustc-программами в
  `D:\Programs\hermes\profiles\code-cloud\cache\scratch\trav_check`
  (вне репозитория).

## HIGH-1. Обход песочницы в `apply live`: `item.id` не санитизуется, `.tmp`-путь строится из него

Файлы: `crates/gearport-migrate/src/live.rs:468-473` (`sibling_tmp`),
`live.rs:348-351` (запись и `rename`), `sandbox.rs:491-497`
(`validate_plan`: `id` — лишь непустая строка).

`sibling_tmp` строит имя `.tmp` как
`target.with_file_name(format!(".{name}.{id}.tmp"))`. `Path::with_file_name`
не отбрасывает разделители и `..`. `validate_plan` не проверяет символы `id`.
Итог: план с `"id": "..\\..\\..\x"` заставляет `apply live` писать через
`fs::write` файл ВНЕ песочницы, затем `rename` растягивает его обратно.

Экспериментальное доказательство (rustc-программа): `id = "..\..\..\evil"`
→ `fs::write(&tmp, b"PWNED")` создал файл
`…\tmp-trav2\sandbox\profiles\evil.tmp` — на два уровня ВЫШЕ целевого
`…\sandbox\profiles\main\`, вне песочницы; `rename` затем сработал.
С достаточным числом `..` примитив записи уходит за корень песочницы.

Влияние: примитив записи/создания файлов вне песочницы (контракт §:
«все записи строго внутри» нарушен). Содержимое ограничено `item_content`
(данные плана), но путь атакующий.

Репродукция: (1) rustc-доказательство (см. выше); (2) концептуально — план
с `id` из `..\` + `gearport migrate apply … --confirm`.

Фикс: ограничить `id` в `validate_plan` символом `[A-Za-z0-9_-]+`, либо
строить `.tmp`-имя из `item.sha256`, а не из `id`.

## MEDIUM-2. Страж `convert --out` — мёртвый код на Windows

Файлы: `crates/gearport-cli/src/cmd/migrate.rs:475-487` (`run_convert`),
`crates/gearport-migrate/src/sandbox.rs:591-598` (`real_config_dirs`).

`real_config_dirs()` возвращает канонические пути; на Windows `canonicalize()`
добавляет verbatim-префикс `\\?\`. Сравнение `out.starts_with(&dir)` идёт
сырого `out` против `\\?\…` → всегда `false`. Инвариант «реальные
конфиг-каталоги отклоняются до записи» не работает.

Экспериментальное доказательство (rustc-программа):
`out_into = C:\Users\Greensneak\.config\gearport\evil.toml`;
`out_into.starts_with(real_dir_canonical)` → `false`,
`out_into.starts_with(real_dir_raw)` → `true`. То есть `canonicalize`
реально ломает сравнение.

Влияние: `gearport migrate convert --out %USERPROFILE%\.config\gearport\x.toml`
(или `%LOCALAPPDATA%\LGHUB`) НЕ отклоняется — можно записать файл в реальный
каталог конфигов.

Фикс: канонализировать `out` (или сравчивать через `normalized_path`)
перед `starts_with`.

## MEDIUM-3. `backup_existing` (sandbox) затирает оригинальный бэкап при повторном apply

Файлы: `crates/gearport-migrate/src/sandbox.rs:832-851`
(плоский `bdir.join("{n}-{name}")`, `fs::copy` перезаписывает),
`live.rs:452-465` (`unique_backup_path` — счётчик-суффикс, фикс wave33
MEDIUM-1, в sandbox НЕ применён), `sandbox.rs:893-918` (идемпотентность
короткая только при `status == "applied"`).

Сценарий: первое применение плана P кончается `partial` (статус не
`applied`) → повторный тот же P: тот же `plan_sha` → тот же `bdir`;
`backup_existing` копирует ТЕКУЩИЙ (уже изменённый первым применением)
файл в то же имя → бэкап ОРИГИНАЛА потери → `rollback` восстановит
промежуточное содержимое, а не исходное.

Влияние: потеря данных при откате частичного применения.

Фикс: `unique_backup_path` в `backup_existing` (как в live.rs).

Примечание: вывод из сравнения кода; точный repro не выполнялся.

## MEDIUM-4. Записи `skipped` ломают `rollback` («нет бэкапа», код 6)

Файлы: `live.rs:319-340` (бэкап создаётся, но в state при skip пишется
`backup: None`), `rollback_manifest.rs:228-244` (фильтр пропускает
`skipped`), `rollback_manifest.rs:196-205` (ветка `else` → «нет бэкапа»,
`ok = false`).

Если цель уже имела верное содержимое (skip), в манифест попадает запись
`skipped` без бэкапа; `rollback` на ней падает в `ok = false` → статус
остаётся `partial`, код 6, хотя ничего не менялось. Все-skipped сценарий
гарантированно ломает откат.

Фикс: `rollback` трактует `skipped` как no-op (пропускает), либо
записывает реальный путь бэкапа.

Примечание: вывод из кода; точный repro не выполнялся.

## MEDIUM-5. `apply_sandbox`: Err-ветка теряет путь бэкапа (асимметрия с live.rs)

Файлы: `crates/gearport-migrate/src/sandbox.rs:990-1006` (`failed` пишется
с `backup: None`), контраст `live.rs:395-408` (фикс wave33 HIGH-2:
`backup`/`was_absent` вынесены из замыкания и сохраняются).

Если ошибка возникает после успешной записи цели (например, падает
`sha256_file(backup)`), в state уходит `failed` с `backup: None`;
`rollback` (фильтр `rollback_manifest.rs:235`) такую запись не восстанавливает
→ прежнее содержимое цели не восстановимо.

Фикс: вынести `backup`/`was_absent` из замыкания, как в `write_live_items`.

## LOW-6. `check_plan_age`: переполнение i64 на абсурдном `built_at`

Файлы: `crates/gearport-migrate/src/sandbox.rs:1224-1237` (`check_plan_age`),
`1286-1295` (`parse_ymd` не ограничивает год), `1318-1328`
(`days_from_civil`: `era * 146_097`).

Год вблизи `i64::MAX` → `era * 146_097` переполняется. В release-сборке
(профиль без `overflow-checks`) значение молча оборачивается (rustc-доказательство:
`days_from_civil(i64::MAX,1,1) = -6.99e18`) → отрицательный epoch → план
«свежий», проверка устаревания обходится. В debug-сборке — паника.

Влияние: обход `--max-age` при вредном плане; паника только в dev-сборках.

Фикс: ограничить диапазон года в `parse_ymd`.

## LOW-7. `write_state`/`write_manifest`/`write_report` не атомарны

Файлы: `crates/gearport-migrate/src/sandbox.rs:812-819, 1065-1072`;
`crates/gearport-migrate/src/rollback_manifest.rs:104-112` (`fs::write` =
truncate + запись).

Крэш во время записи оставляет портый `apply-state.json`/`manifest.json`
→ `read_state`/`read_manifest` → `BadState`/`BadManifest`; журнал отката
теряется, хотя целевые файлы могли быть уже записаны. Для сравнения,
`write_output_atomically` (CLI) атомарен (`.tmp` + `rename`).

Фикс: писать состояние/журнал через temp+rename.

## INFO-8. `convert --force` молча перезаписывает старый `.bak`

`crates/gearport-cli/src/cmd/migrate.rs:521-534`: `fs::copy` в `<имя>.bak`
без проверки существования — предыдущая `.bak` теряется.

## INFO-9. Ошибки CLI выходят кодом 1, вне контракта §7

`crates/gearport-cli/src/main.rs:9` возвращает `Result<ExitCode>`; любой
`Err` → код 1, не один из 0/2/4/5/6.

## Чисто (проверено, находок нет)

- `options_plus.rs`: чтение-онли, паник вне тестов нет, плохой JSON
  покрывается тестами (`plan_bad_json_is_an_error_not_a_panic` и др.).
- `lib.rs`: только ре-экспорты.
- `resolve_target` (sandbox.rs:697-744): лексические проверки и
  симлинк-проверка по канонизированным предкам — корректны для `target.path`
  (но НЕ для `id` — см. HIGH-1).
- `backup_live_target`/`unique_backup_path` (live.rs:425-465): коллизии
  имён бэкапов закрыты (wave33 MEDIUM-1).
- Дубли целей и `id` (sandbox.rs:478-497, live.rs:202-212) — отклоняются.
- Идемпотентность `apply` (та же `plan_sha` + `applied`) — работает.

## Приложение: доказательства (rustc, вне репозитория)

1. `sibling_tmp`-трюализм: `id = "..\..\..\evil"` → `fs::write` создал
   `…\sandbox\profiles\evil.tmp` (вне целевой директории, внутри песочницы
   на один уровень выше); при большем числе `..` — за корень.
2. `canonicalize`-вербатим: `Path::starts_with(\\?\…)` против сырого пути →
   `false`; страж `convert --out` не срабатывает.
3. `days_from_civil` с `i64::MAX` год → молчае обёрнутое значение
   (отрицательный epoch), без паники в `-O`.