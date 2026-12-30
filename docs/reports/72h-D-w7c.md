# 72h-D-w7c: закрытие находок аудита security-audit (gearport-migrate / gearport-legacy)

Дата: 28.12.2026. Ветка: `wave15/w7`, worktree `D:\work\gearport-wt\w7`.
Зона изменения: `crates/gearport-migrate/**`, `crates/gearport-legacy/**`.
Основание: `docs/reports/security-audit.md` (аудит 28.12.2026).

## Замечание о классификации

В аудите нет находок уровня critical или high. Максимальный уровень в
отчёте - MEDIUM (находка 1). Закрыты все находки, относился к зоне игры
и подпадающие под рекомендацию аудита: 1 (MEDIUM), 2 (LOW), 4 (LOW).
Остальные (3, 5, 6, 7) - INFO либо вне зоны изменения (находка 6 -
`gearport-cli/src/cmd/devices.rs`), задокументированы как принятые
ограничения без изменения кода.

## Что сделано

### Находка 1 (MEDIUM): `ensure_sandbox` - односторонняя и неканонная проверка пересечения

`crates/gearport-migrate/src/sandbox.rs`:

- Новая функция `normalized_path`: канонизация пути (`canonicalize`),
  с удалением `\\?\`-префикса Windows и приведением к нижнему регистру
  (пути Windows не регистрозависимы; канонизация разрешает `..`,
  альтернативные регистры и джамкшены).
- Новая функция `paths_overlap`: сравнение в обе стороны - песочница
  внутри конфиг-каталога, конфиг-каталог внутри песочницы и равенство
  обрабатываются одинаково.
- `ensure_sandbox` сравнивает нормализованные пути в обе стороны
  (`dir` против каждого `cfg`), пересечение - ошибка
  `SandboxError::Overlap` (код 2) до создания каталогов.
- Случай из аудита `--sandbox %USERPROFILE%\.config` (песочница -
  родитель `.config\gearport`) теперь отклоняется.
- Альтернативные формы пути (иной регистр, `..`-компоненты) схлопываются
  в каноническую форму и не обходят проверку.

### Находка 2 (LOW): `resolve_target` - симлинки

`crates/gearport-migrate/src/sandbox.rs`:

- После лексической проверки `resolve_target` канонизирует самого
  глубокого существующего предка цели (или саму цель, если она
  существует) и требует, чтобы канонический путь оставался внутри
  канонизированной песочницы. Заранее подложенный симлинк внутри
  песочницы, уводящий `fs::write` наружу, отклоняется до записи
  (`OutsideSandbox`, код 2).
- Если песочница не канонизируется (вымышленный путь в юнит-тестах),
  проверка пропускается, а лексические ограничения продолжают
  действовать.

### Находка 4 (LOW): тихое перезаписывание существующих файлов в `--dest`

`crates/gearport-migrate/src/backup.rs`:

- Новый вариант `BackupError::WouldOverwrite`.
- `backup_ghub_settings` (публичный API без изменений по сигнатуре)
  теперь отклоняет повторный запуск, если `dest_dir` уже содержит
  `settings.db` (или `-wal`/`-shm`), до какой-либо записи.
- `backup_ghub_settings_with(ghub_dir, dest_dir, force)` - явный
  путь перезаписи; `backup_ghub_settings` - тонкая обёртка над
  `backup_ghub_settings_with(..., false)`.
- `main.rs` (CLI `backup`): флаг `--force` для замены существующей
  копии; по умолчанию - отказ.

### Находка 3 (LOW) и 5-7 (INFO)

Не меняются: находка 3 - хэш только дедуп-маркер, риск на стороне
получателя плана; находки 5 (имена не-секретных значений реестра),
7 (доверие переменным окружения) - принятое ограничение аудита;
находка 6 - `gearport-cli/src/cmd/devices.rs`, вне зоны изменения.

## Тесты

`crates/gearport-migrate/src/sandbox.rs`:

- `ensure_sandbox_rejects_parent_of_config` - песочница-родитель
  конфиг-каталога отклоняется.
- `ensure_sandbox_canonicalizes_dotdot_paths` - `..`-форма пути
  схлопывается канонизацией в пересечение.
- `resolve_target_rejects_symlink_escape` (Windows) - симлинк внутри
  песочницы, уводящий наружу, отклоняется до записи; при отсутствии
  прав на создание симлинков тест пропускается с пометкой.

`crates/gearport-migrate/src/backup.rs`:

- `existing_dest_files_are_refused_without_force` - повторный запуск
  без `--force` отклоняется с `WouldOverwrite`, старая копия
  не тронута; с `force=true` перезапись выполняется.

## Проверка

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-migrate -p gearport-legacy`
  - 92 + 68 + 3 теста, все зелёные.
- `D:\work\gearport\cargo-msvc.cmd check -p gearport-cli` - KE (клиент
  `gearport-migrate`) компилируется без изменений API.
- Публичные API не изменены по сигнатурам: `ensure_sandbox`,
  `backup_ghub_settings`, `apply_sandbox`, `verify_sandbox`,
  `rollback_sandbox`; добавлены только `backup_ghub_settings_with`
  и `BackupError::WouldOverwrite`.
- `cargo clippy -p gearport-migrate -p gearport-legacy --all-targets --
  -D warnings`: те же 10+16 ошибок, что и на базовом дереве (`D:\work\gearport`,
  до правок): все в `plan.rs` и `sqlite_ro.rs`, ни одной в изменённых файлах.
  Ошибки существуют в репозитории и вне зоны этой задачи.
- `cargo fmt`: новых отклонений в `backup.rs`/`main.rs` нет; базовое дерево
  уже имеет 61 отклонение rustfmt в `gearport-migrate` (расхождение
  конфигурации и кодовой базы), не вводится новых.
- `gearport-legacy` не изменён: по аудиту находок уровня critical/high
  в нём нет; `SimulatedDevice` не держит HID-хэндл, запись - dry-run.