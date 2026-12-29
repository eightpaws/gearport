# Волна 47: F-1 - обход проверки реальных конфиг-каталогов в `migrate convert --out`

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w1`,
ветка `wave47/w1`. Находка: `docs/reports/bugs-wave46-1-cli.md` F-1
(HIGH).

## Что исправлено

`cmd/migrate.rs::run_convert` отказ отклонял `--out`, если путь
побайтово (`Path::starts_with`) начинался с одного из канонических
реальных конфиг-каталогов. На Windows это обходимо:

1. `..`-ход (`%LOCALAPPDATA%\LGHUB\..\LGHUB\evil.toml`) - `starts_with`
   сравнивает посимвольно, компонент `..` ломает совпадение, а ФС
   Windows разрешения `..` при открытии файла;
2. регистр (`c:\users\...\lghub\...`) - ФС регистронезависима,
   сравнение - нет;
3. 8.3-форма (`C:\Users\GREENS~1`) - канонический конфиг-каталог не
   совпадает по строке.

Замена: в `gearport-migrate::sandbox` добавлена публичная
`path_escapes_real_config_dirs(path, forbidden)`, которая сравнивает
пути через существующий в этом же модуле механизм `normalized_path` /
`paths_overlap` (канонизация самого глубокого существующего предка +
хвост, снятие `\\?\`-префикса, нижний регистр, пересечение в обе
стороны). `run_convert` теперь получает отказ через неё; тестовый шов
`forbidden: Option<&[PathBuf]>` - по образцу `ensure_sandbox`.
Поведение по кодам выхода не изменилось: `2` - путь отклонён.

## Файлы

- `crates/gearport-migrate/src/sandbox.rs` - новая
  `path_escapes_real_config_dirs`; тесты:
  `path_check_catches_dotdot_and_missing_ancestor` (`..`-ход и путь
  через несуществующий каталог),
  `path_check_is_case_insensitive_on_windows` (регистр),
  `path_check_catches_symlink_escape` (симлинк/джамкшен; пропускается
  без прав на симлинки), `path_check_catches_external` - в
  `openlogi-cli`.
- `crates/openlogi-cli/src/cmd/migrate.rs` - `run_convert`
  переписан на `sandbox::path_escapes_real_config_dirs`; шов
  `run_convert_with_forbidden`; тест
  `convert_run_rejects_out_path_names_real_config_dir`: прямой
  путь, `..`-ход, регистр, разрешённый внешний путь.
- `tools/sandbox_apply.py` - Python-двойник содержит ту же проверку
  (`ensure_sandbox`); вне зоны волны, не менялся (см. ниже).

## Верификация

`D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli -p
gearport-migrate` - зелёные (см. итог в чате; логи прогонов -
`cache\scratch`).

## Что НЕ покрыто (намеренно)

- `tools/sandbox_apply.py` (`ensure_sandbox_for_paths`) делает
  `endswith`/`startswith` на нормализованных путях Python - там
  канонизация и `..` уже схлопнуты `Path.resolve()`, но регистр-обход
  возможен; Python-двойник вне зоны задачи (волна 47, F-1 - Rust).
- `live.rs::apply_live` использует `ensure_sandbox` - он уже
  канонизирует обе стороны, обход `..`/регистра там закрыт; изменений
  не требуется.