# 72h-H-w1b — релизная сборка и манифест артефактов (wave19/w1)

Дата: 2026-12-28
Worktree: D:\work\gearport-wt\w1, ветка wave19/w1

## Что сделано

Новый `scripts/build-release.cmd`:

- `cargo-msvc.cmd build --release -p gearport-cli -p gearport-desktop`
- копирует артефакты в `dist\`:
  - `gearport.exe` — бинарь `gearport-cli` (`[[bin]] name = "gearport"`)
  - `gearport-desktop.exe` — бинарь `gearport-desktop`
- пишет `dist\MANIFEST.txt`: дата/коммит/ветка/версия/хост/тулчейн + имя,
  размер в байтах и SHA-256 для каждого артефакта.

Скрипт работает по образцу существующих `scripts\ci-check.cmd` /
`scripts\demo-dry-run.cmd`: та же обёртка `D:\work\gearport\cargo-msvc.cmd`,
и он сам делает `cd /d "%~dp0.."`, потому что обёртка не задаёт каталог.

Замеченная по ходу дела ловушка: в файле `D:\work\gearport\cargo-msvc.cmd`
(рабочее дерево) строка `cd /d D:\work\gearport` есть, а в `_tracked` версии
её нет. Скрипт вызывает обёртку и сам ставит каталог, поэтому сборка
гарантированно идёт в этот ворктри. Добавлена защитная проверка: если
`target\release` не был создан здесь, манифест не пишется — он не сможет
поручиться за чужую сборку.

## Результат сборки

Прогон 1 (чистый профиль):

- Команда: `D:\work\gearport\cargo-msvc.cmd build --release -p gearport-cli -p gearport-desktop`
- Результат: success
- Время: 10m 02s, профиль `release` (LTO fat, codegen-units=1)
- Ошибок: 0
- Лог: D:\work\gearport-wt\w1\target\build-release.log

Прогон 2 (проверка повторного запуска):

- Результат: success, 0.93s
- Артефакты и хеши — те же самые (пересборка не меняла байты)

## Артефакты

| Имя | Размер (байт) | MiB | SHA-256 |
|---|---|---|---|
| gearport.exe | 13103616 | 12.50 | 29DA723F662EF6877AE2AC0B26FA902FB0DAE841747F95BADA5ACDFFA2DBECAF |
| gearport-desktop.exe | 43094528 | 41.10 | 459CC772E7F6C81C48973BCD96F78F61C8C09627592851316AE1ED73FE87C3E1 |

Итого 56198826 байт (~53.6 MiB).

## Чем проверено

- Независимый пересчёт хешей (`Get-FileHash`, PowerShell) — совпал с
  значением в `MANIFEST.txt` по обоим артефактам.
- `cmp` с `target\release\` — копия в `dist\` байт-в-байт идентична.
- `gearport.exe --version` → `gearport 0.1.0`, код выхода 0.
- Обёртка `cargo-msvc.cmd --version` вернула `cargo 1.101.0` — тот же
  тулчейн, что записан в манифест.
- Сборка ушла в этот ворктри: `D:\work\gearport\target\release\*.exe`
  отсутствует, артефакты есть только в `w1\target\release\`.
- `.gitignore`: добавлен `/dist/`, иначе `git add -A` утащил бы 56 МБ
  бинарников в репозиторий. Проверено `git check-ignore`.

## Предупреждения сборки (не ошибки, не исправлялись — вне минимальной правки)

- `gearport-desktop`: `method surface is never used`
  (crates/gearport-desktop/src/ui/carousel.rs:111)
- `gearport-desktop`: `method value_entry is never used`
  (crates/gearport-desktop/src/ui/slider_row.rs:94)
- `gearport-desktop`: `unused dependency gearport-permissions`
  (crates/gearport-desktop/Cargo.toml:26)
- корень: `unused field description in workspace.package` (Cargo.toml:47)

## Коммит

`wave19: release-build` — `scripts/build-release.cmd`, `dist/` в
`.gitignore`, этот отчёт.