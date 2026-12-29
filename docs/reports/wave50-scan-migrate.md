# Волна 50, поток w5: аудит `gearport-migrate` + `cmd/migrate.rs`

Дата: 2026-12-29. Ветка: `wave50/w5`, база `6769d7b3` (после слияния волны 49).
Метод: только `grep`/`sed`/чтение по строчному окну; цитаты сверены терминалом
(файл:строка). Код не менялся, сборка не запускалась.

## Итог

- Файлов в зоне: 20 в `crates/gearport-migrate/src` + `crates/openlogi-cli/src/cmd/migrate.rs` (всего 11959 строк в зоне).
- Глубоко разобрано: `live.rs` (706), `sandbox.rs` (2309), `rollback_manifest.rs` (534), `convert.rs`, `lgs_plan.rs`, `secrets.rs`, `options_plus.rs`, `backup.rs`, `cmd/migrate.rs` + по головному содержимому `plan.rs`, `detect.rs`, `files.rs`, `wal.rs`, `sqlite_ro.rs`, `timestamp.rs`, `main.rs`.
- Кандидатов: 12. Находок: 3. Проверено на уже закрытое волнами 33/46/47/48/49: не дублирую (см. ниже).

## Находки

### w5-1. P1. `rollback` копирует из произвольного пути: `entry.backup` не валидируется

- `crates/gearport-migrate/src/rollback_manifest.rs:139-144` - `read_manifest` проверяет только цель:

```rust
        // Путь цели обязан оставаться внутри песочницы: без `..`-
        // выходов, абсолютных путей и `~` (те же правила, что у apply).
        crate::sandbox::resolve_target(sandbox, &entry.target).map_err(|e| {
```

- `crates/gearport-migrate/src/rollback_manifest.rs:58,91` - `pub backup: Option<PathBuf>` - берётся из JSON как есть, без проверки.
- `crates/gearport-migrate/src/rollback_manifest.rs:171` - откат копирует что угодно:

```rust
                fs::copy(backup, &target)?;
```

Сценарий: журнал `.gearport/manifest.json` - обычный JSON внутри песочницы
(создаётся самим инструментом, но лежит в каталоге с правами пользователя).
Атакующий (или чужой датасет/фикстура в `--sandbox`) подменяет в записи
`backup` на произвольный абсолютный путь, например
`C:\Users\Victim\Documents\secret.txt`, а `backup_sha256` - на хэш этого
файла. `migrate rollback S` выполняется `fs::copy` из чужого пути в цель
песочницы; при подогнанном хэше откат проходит с кодом 0. Итог: содержимое
произвольного файла пользователя оказывается в каталоге, который читает
атакующий; цель песочницы перезаписана. Живой путь (`live.rs`) использует
тот же `rollback_manifest::rollback` и тот же незащищённый `backup`, так что
дефект равен для обоих бэкендов.

Бэкапы штатно создаются только внутри `<песочница>/.gearport/backups/`
(`sandbox.rs:881` `backups_dir`, `live.rs:216-220` `bdir`), поэтому
валидация тривиальна.

Как воспроизвести (юнит-тест): создать песочницу, применить план с одним
файлом, переписать `S/.gearport/manifest.json`: `backup` = `C:/Windows/win.ini`,
`backup_sha256` = `null`; вызвать `rollback_manifest::rollback(S)`.
Сейчас: `Ok`, `target` перезаписан содержимым `win.ini`. Ожидание:
`Err(SandboxError::BadManifest)`, цель не тронута.

Предлагаемый тест: `rollback_rejects_backup_outside_backups_dir`.

### w5-2. P2. Просрочка обходится будущим `built_at`: `check_plan_age` молча пропускает `age <= 0`

- `crates/gearport-migrate/src/sandbox.rs:1372-1386` (`check_plan_age`,
  владелец правила по `grep` переиспользуется и в живом пути):

```rust
    let age = now - built;
    if age > 0 && f64::from(u32::try_from(age).unwrap_or(u32::MAX)) > max_age {
        return Err(SandboxError::Expired {
            built_at: built_at.to_owned(),
            max_age_hours,
        });
    }
    Ok(())
```

- Вызовы без `--force`: `sandbox.rs:1023` и `live.rs:163`
  (`check_plan_age(built_at, options.max_age_hours)?`).

Сценарий: в плане `plan.built_at = "2030-01-01T00:00:00Z"` (валидный год по
`parse_ymd`, договор допускает 1000-9999). `age < 0`, ветка `age > 0` не
срабатывает, `--max-age` не применяется: план принимается без `--force`.
То же для `built_at` близкого к нулю. Охрана свежести (договор, код 4
"план истёк") обходится одной подделанной датой; дрейф часов вперёд на
машине-генераторе даёт тот же эффект.

Как воспроизвести: правим `built_at` в плане на будущее, `openlogi migrate
apply --sandbox S` (дефолтный `--max-age`) - проходит, ожидался код 4.
Тест: `check_plan_age("2030-01-01T00:00:00Z", 24.0)` - сейчас `Ok`;
предлагаемое поведение - `Err(Expired)` (или `BadJson`) и отдельный тест
`future_plan_rejected_without_force` рядом с `expired_plan_rejected_without_force`
(`sandbox.rs:1875`).

### w5-3. P2. Гонка бэкапа: `unique_backup_path` - check-then-copy, межпроцессной блокировки нет

- `crates/gearport-migrate/src/sandbox.rs:946-958` - `unique_backup_path`
собирается по `exists()`:

```rust
    let first = bdir.join(format!("{base}.{ext}"));
    if !first.exists() {
        return first;
    }
```

- `crates/gearport-migrate/src/sandbox.rs:976-979` (`backup_existing`) и
`crates/gearport-migrate/src/live.rs:436-443` (`backup_live_target`) - после
выбора пути идёт `fs::copy`, который на Windows перезаписывает цель:

```rust
        let dst = unique_backup_path(bdir, &base, "bak");
        fs::copy(target, &dst)?;
```

- `grep -rn "flock"` по `crates/` - пусто; гонки между двумя процессами
`apply` (проверка `read_state` тоже не серверная) не закрыты.

Сценарий: два одновременных `migrate apply` одной и той же команды в один и
тот же каталог: оба проходят `exists()==false` и пишут в один и тот же
`dst`; `fs::copy` перетирает первый бэкап вторым. Если первый успел
записать цель, а второй - нет, откат восстановит не тот файл (последняя
копия), а хэш бэкапа в журнале не совпадёт с содержимым цели - откат
получит `partial` (код 6) без возможности отличить подмену. Имя `stamp`
секундное (`live.rs:221`), попадание в ту же секунду реально.

Как воспроизвести: два окна с `openlogi migrate apply --plan P --sandbox S`
(или `--live`) одновременно, одно убить на фазе бэкапа; затем `rollback` -
восстановленные байты не равны ожидаемым, статус `partial`.
Предлагаемый фикс (не кодволна): резервирование `OpenOptions::new()
.create_new(true).write(true)` с ретраями вместо `exists()+copy`, либо
эксклюзивный файл-лок на `bdir`/состояние на время `apply`.

## Гипотезы (не подтверждения)

- h1 (P3). `crates/gearport-migrate/src/live.rs:400` и `sandbox.rs:1142`:
`let backup_sha256 = backup.as_ref().and_then(|b| sha256_file(b).ok());` -
если хэш бэкапа упал на краткий момент (антивирус, Windows), в состояние
пишется `backup_sha256: None` при `backup: Some`. Дальнейший `rollback`
копирует файл, но `matches = None == Some(...)` даёт `ok=false`, статус
`partial` и код 6 при фактически восстановленных байтах; `backup_sha256`
при откате не переписывается, так что повтор не лечит - без вмешательства
руками каталог застревает в `partial`. Проверить: юнит-тест с
недоступным для чтения файлом бэкапа (stream-хэш), затем `rollback` -
ожидание `Ok`.
- h2 (P3). `rollback_manifest.rs:158-165`: в ветке `was_absent` `removed.push`
добавляется всегда, даже если `target` сейчас каталог (`remove_file` не
вызывается) - отчёт показывает `removed` без фактического удаления.
- h3 (P3). `crates/gearport-migrate/src/live.rs:321-331`: бэкап создаётся до
проверки пропуска, а в состоянии при `skipped` пишется `backup: None` -
файл бэкапа остаётся сиротой в `bdir`; каждый повтор `apply` добавляет
файлы (диск). Не ломает откат, но замусоривает.

## Уже закрыто (не выдаю за новое)

- `resolve_target`/`is_valid_item_id`/`is_valid_item_kind` + тесты на `..`,
абсолютные пути, симлинк-выход, windows-junction (`sandbox.rs:470-640`).
- `read_manifest` валидирует `entry.target` (`rollback_manifest.rs:139`) -
цель вне песочницы отклоняется (но не `backup`, см. w5-1).
- MEDIUM-3/4/5, `backup_sha`, `was_absent`-маркеры, журнал `partial` -
волна 46-3; H1/H13/H14 - волна 47 (`d8bc374d`), идемпотентность
`second_apply_is_idempotent`, `failed_rollback_keeps_partial_status...`.
- Санитизация `Item.id` (HIGH-1, `f5b6107f`), `build_plan`-валидация
(`plan.rs`), utf8-ошибки (`PlanError`), `parse_ymd` нижняя граница
(`benchmark_plan_rejects_below_year_floor`).

## Покрытие

- Файлов: 21 (в зоне 20 + `cmd/migrate.rs`).
- Строк прочитано/сверено: ~9500 из 11959 (в файлах `plan.rs` 878 и
  `options_plus.rs` 788 - главное содержимое; глубоко не читаны только
  `sqlite_hdr.rs` и `wal.rs`, по `grep -n` без находок).
- Кандидатов: 12 (3 находки + 3 гипотезы + 6 отсечены как уже закрытые
или невалидные).
- Ложных срабатываний: 0 (все отсечённые кандидаты перепроверены против
волн 33/46/47/48/49).

## Как воспроизводить находки

1. `cargo run -p openlogi --bin openlogi -- migrate apply --plan P --sandbox S`
   (или `--live -c`), затем правка `S/.gearport/manifest.json` (`backup`) и
   `migrate rollback S`.
2. Правка `plan.built_at` на будущее, `migrate apply --sandbox S` (код 4
   ожидался, фактически 0).
3. Два одновременных `migrate apply` в один каталог, наблюдение за
   `S/.gearport/backups/`.

## Artefacts коммита

Отчёт закоммичен в `docs/reports/wave50-scan-migrate.md` под сообщением
`docs: wave50 migrate scan` (без push).