# Ревью волны 5

Дата: 2026-12-28. Зона: коммиты `767a7cdd..e8e5f787` (27 файлов, +3627 / -125).
Ветка: `wave6/w5`, worktree `D:\work\gearport-wt\w5`. Код в этом отчёте не менялся.

## Вердикт

Критических проблем нет. Утечек секретов в коде, тулах и отчётах не найдено
(проверка `git grep` по паттернам `ghp_`, `github_pat_`, `AKIA`, `BEGIN PRIVATE
KEY`, `Bearer`, `token=`, `api_key`, `password`; совпадения только в тексте
инструкций по поиску). Одна высокая проблема: дерево не проходит
`cargo fmt --all -- --check`, а CI-джоба `rustfmt` запускает именно эту
команду (`.github/workflows/ci.yml:101`) - пуш волны 5 уронит CI.

## Проверено

- `cargo-msvc.cmd test -p gearport-migrate` - 34/34 тестов прошли (backup,
  ghub, lgs, secrets, sqlite header, timestamp, files, timestamp).
- `cargo-msvc.cmd test -p gearport-qa` - 17/17 прошли, включая корпусные
  спецификации (рефлекс G512 покрывается существующим фитксом `g512-001`,
  добавленным до волны 5, коммитом `fe60c43f`).
- `cargo-msvc.cmd clippy -p gearport-migrate -p gearport-qa --all-targets` -
  чисто, кроме одного существующего предупреждения `unused field description`
  в `workspace.package` (введено апстрим-коммитом `fe60c43f`, не волна 5).
- `cargo-msvc.cmd fmt --all -- --check` - КРАСНО (см. H1).
- Чтение кода: `gearport-migrate` (main, ghub, lgs, lgs/windows, secrets,
  sqlite_hdr, timestamp, files, backup, detect), `gearport-qa` (либа,
  мок-драйвер, проптесты), `tools/migrate_plan.py`,
  `tools/differential_runner.py`, `tools/probe_common.py`,
  `docs/GEARPORT-CODE-MAP.md`, отчёты `72h-*`, `devinfo-live.md`,
  `wave4-review.md`.

## H1. Формат: волна 5 ломает CI-джобу rustfmt (высокая)

`crates/gearport-qa/src/lib.rs` (волна 5: `f4dc870f`, `da6f34d7`, `927e8dcb`)
не проходит `cargo fmt --all -- --check`: расхождения на строках 171
(перенос в `MockDriverExchange`), 231 (порядок импортов), 389 (тест
`mock_driver_fixture_...`), 599 (блок `proptest`). Отчёт `72h-D-w2` заявлял
«`cargo-msvc.cmd fmt -- --check`: чисто», но это была проверка области
`gearport-migrate`, а QA-крейт формат не покрывал; `72h-C-w1b` (отчёт QA)
вообще не упоминал fmt.

Дополнительно в красной зоне, но вне зоны волны 5 (претензии не к волне 5
как к автору, но пуш всё равно заблокируют): `crates/gearport-legacy`
(7 файлов, волна 4) и `crates/openlogi-cli/src/cmd/devices.rs` с
`crates/openlogi-core/src/binding/gaming.rs` (апстрим-файлы, не менялись
в волнах 4-5).

Фикс: `cargo fmt --all` и проверка `cargo fmt --all -- --check` перед пушем.
Код при этом не менялся (задача ревью - «код не менять»), но без фикса
волна 5 непушабельна.

### M1. LGS `uninstall_scan` берёт первое совпадение «logitech gaming» (средняя)

`crates/gearport-migrate/src/lgs/windows.rs:138-163`: обход HKLM Uninstall
возвращает версию первого продукта, чей DisplayName содержит «logitech
gaming». Если на машине стоит другой продукт с таким подстрочным именем
(набор периферии, старая упаковка), версия в отчёте будет чужой. Это
отчёт-маркер, а не данные миграции, поэтому риск низкий, но для отчёта
«что установлено» лучше сверяться с полным именем «Logitech Gaming
Software» и брать максимум версии. Аналогичное поведение уже было в
`tools/lgs_probe.py` (волна 4), то есть это не регрессия, а унаследованная
особенность детекции.

### M2. `migrate_plan.py`: маскирование только верхнего уровня (средняя)

`tools/migrate_plan.py:59-62` (`mask_dict`) маскирует ключи, попавшие в
чёрный список `probe_common.name_is_secret`, только на верхнем уровне
словаря. Скрытая вложенная пара вида `{"data": {"serialNumber": "..."}}`
пройдёт в план как есть (имя `data` не секретное, а вложенное значение не
проверяется). В текущей схеме G HUB `settings.db` такого нет, и значения
приходят из `knownList`/`profiles` с плоскими именами, но для «никогда не
печатать секреты» рекурсивная маска дешевле, чем аудит схемы на каждое
изменение G HUB. Отмечается как защита в глубину, не как активная утечка.

### M3. Контракт кодов выхода `backup` (низкая)

`crates/gearport-migrate/src/main.rs:5-6` документирует «2 - нет
источника», но `backup` без `settings.db` выходит с кодом 1 (ошибка
`anyhow`); код 2 есть только у `detect`. Либо поправить комментарий в
main.rs, либо вернуть 2 и из `backup`. Контракт лучше согласовать.

### L1. Русские комментарии в `main.rs:5-6`

Остальной код и документация - на английском (AGENTS.md: все
GitHub-артефакты на английском). Стилевая проблема, не ошибка.

### L2. Зависимости вне workspace

`crates/gearport-migrate/Cargo.toml`: `winreg = "0.55"`;
`crates/gearport-qa/Cargo.toml`: `proptest = "1.12"` - не через
`[workspace.dependencies]`. Остальные зависимости крейтов идут через
workspace. Стиль, не нарушение.

### L3. `GEARPORT-CODE-MAP.md:6` - «23 крейта + xtask»

Фактически в `Cargo.toml` 25 членов: 24 крейта + `xtask` (волна 3 добавила
`openlogi-flow`, волна 4 - `gearport-legacy`, волна 5 - `gearport-migrate`).
В карте v2 счёт занижен на единицу; поправить при обновлении карты.

### L4. Тест `json_carries_no_secret_shaped_tokens` (`detect.rs:152`)

Проверяет только пустой отчёт. Реальная поверхность риска - пути и
значения с живого хоста (пути содержат `C:\Users\<имя>`), и они не
покрыты. Не критично для ревью: защита секретов идёт через `secrets.rs`
(протестирован), но название теста шире фактического покрытия.

### L5. Хардкод пути в `tools/migrate_plan.py:302`

`default=Path(r"C:\Users\Greensneak\AppData\Local\LGHUB\settings.db")` -
личный путь в исходнике. У `tools/ghub_probe.py:29` то же самое (за
пределами волны 5). По умолчанию лучше
`Path.home() / "AppData/Local/LGHUB/settings.db"`.

## Что проверено хорошо

- `gearport-migrate` полностью read-only: реестр открывается только
  `KEY_READ`, БД - только `PRAGMA query_only`, запись точечная
  (`backup`/`copy_verified`).
- `secrets.rs` и `probe_common.py` - один и тот же чёрный список,
  нормализация имён, чёрный список сильнее белого списка в
  `classify()` - корректно и протестировано.
- `copy_verified` хеширует и источник, и копию, сверяет SHA-256,
  возвращает хеш копии; ошибки - по контракту.
- `sqlite_hdr.rs`: проверка магического заголовка, версии, размера
  страницы; тесты покрывают битые заголовки.
- Фикстуры QA не менялись; проптесты проверяют случайные входы,
  генерируемые стратегиями `proptest` (включая запрет секретных имён).
- Отчёты 72h-* и `devinfo-live.md` не содержат секретов, токенов или
  ключей; `devinfo-live.md` - стандартный вывод диагностики.
- содержимое `code-map` v2 в целом точное (кроме L3).

## Условие мержа

1. Поправить формат (`cargo fmt --all`) и прогнать
   `cargo fmt --all -- --check`;
2. Остальное - по желанию мейнтейнера (M1-M3, L1-L5), на блокер не тянут.